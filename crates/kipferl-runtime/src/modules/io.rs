//! `io`: files in memory, and the public names of the `_io` classes.
#![expect(
    clippy::significant_drop_tightening,
    reason = "The interpreter is single-threaded, so no lock here is ever contended."
)]
use std::collections::VecDeque;
use std::ffi::CStr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use kipferl_pocketpy_sys as ffi;

use super::codec::{code_points, push_code_point};
use super::file_types::{exit, limit, write_lines};
use super::py_api::{
    Args, Py, PyResult, bind, callback, drop_state, method, module, new_object, new_type, property,
    raise_named, run_python_asset, type_error, type_object, value_error,
};
use super::text_methods::arity;
use super::text_stream::Newline;
use crate::native::{Callback, NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"io",
    // Not `Extend`: loading the engine's own `io` replaces `builtins.open` with
    // its old file class, long after the runtime installed the right one.
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

/// A seekable buffer of bytes or code points.
struct Memory<T> {
    data: Vec<T>,
    position: usize,
    closed: bool,
    newline: Newline,
}

struct BytesState(Mutex<Memory<u8>>);
struct TextState(Mutex<Memory<u32>>);

fn guard<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Copy + Default> Memory<T> {
    const fn new(newline: Newline) -> Self {
        Self {
            data: Vec::new(),
            position: 0,
            closed: false,
            newline,
        }
    }

    fn rest(&self) -> &[T] {
        self.data.get(self.position..).unwrap_or_default()
    }

    fn take(&mut self, size: usize) -> Vec<T> {
        let rest = self.rest();
        let taken = rest.get(..size).unwrap_or(rest).to_vec();
        self.position = self.position.saturating_add(taken.len());
        taken
    }

    fn write(&mut self, items: &[T]) {
        if items.is_empty() {
            return;
        }
        if self.data.len() < self.position {
            self.data.resize(self.position, T::default());
        }
        let end = self
            .position
            .saturating_add(items.len())
            .min(self.data.len());
        self.data.splice(self.position..end, items.iter().copied());
        self.position = self.position.saturating_add(items.len());
    }
}

fn initialize(_: Value) {
    let (Some(io), Some(core)) = (module(c"io"), module(c"_io")) else {
        return;
    };
    let base = |name: &CStr| core.dict_attribute(name).and_then(|class| class.as_type());
    let (Some(buffered), Some(text)) = (base(c"_BufferedIOBase"), base(c"_TextIOBase")) else {
        return;
    };
    let bytes = new_type(core, c"BytesIO", buffered, Some(drop_state::<BytesState>));
    let string = new_type(core, c"StringIO", text, Some(drop_state::<TextState>));
    bind_bytes(bytes);
    bind_string(string);
    run_python_asset!(io, c"io.py", "python/io.py");
}

fn bind_all(value_type: ffi::py_Type, methods: &[(&'static CStr, Callback)]) {
    for (name, callback) in methods {
        method(value_type, name, *callback);
    }
}

fn bind_bytes(value_type: ffi::py_Type) {
    let class = type_object(value_type);
    bind(class, c"__new__(cls, *args, **kwargs)", new_bytes);
    bind(class, c"__init__(self, initial_bytes=b'')", fill_bytes);
    bind_all(
        value_type,
        &[
            (c"read", bytes_read),
            (c"read1", bytes_read),
            (c"readline", bytes_read_line),
            (c"readlines", bytes_read_lines),
            (c"readinto", bytes_read_into),
            (c"readinto1", bytes_read_into_once),
            (c"write", bytes_write),
            (c"writelines", write_lines),
            (c"seek", bytes_seek),
            (c"tell", bytes_tell),
            (c"truncate", bytes_truncate),
            (c"getvalue", bytes_value),
            (c"getbuffer", bytes_value),
            (c"close", bytes_close),
            (c"flush", bytes_check),
            (c"readable", bytes_yes),
            (c"writable", bytes_yes),
            (c"seekable", bytes_yes),
            (c"isatty", bytes_no),
            (c"__enter__", bytes_enter),
            (c"__exit__", exit),
            (c"__iter__", bytes_enter),
            (c"__next__", bytes_next),
        ],
    );
    property(value_type, c"closed", bytes_closed);
}

fn bind_string(value_type: ffi::py_Type) {
    let class = type_object(value_type);
    bind(class, c"__new__(cls, *args, **kwargs)", new_string);
    bind(
        class,
        c"__init__(self, initial_value='', newline='\\n')",
        fill_string,
    );
    bind_all(
        value_type,
        &[
            (c"read", string_read),
            (c"readline", string_read_line),
            (c"readlines", string_read_lines),
            (c"write", string_write),
            (c"writelines", write_lines),
            (c"seek", string_seek),
            (c"tell", string_tell),
            (c"_newline", string_newline),
            (c"truncate", string_truncate),
            (c"getvalue", string_value),
            (c"close", string_close),
            (c"flush", string_check),
            (c"readable", string_yes),
            (c"writable", string_yes),
            (c"seekable", string_yes),
            (c"isatty", string_no),
            (c"__enter__", string_enter),
            (c"__exit__", exit),
            (c"__iter__", string_enter),
            (c"__next__", string_next),
        ],
    );
    property(value_type, c"closed", string_closed);
    property(value_type, c"line_buffering", string_no);
    property(value_type, c"encoding", string_none);
    property(value_type, c"errors", string_none);
    property(value_type, c"newlines", string_none);
}

fn position(value: usize) -> Py {
    Py::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

/// An optional size of at least zero, for `truncate`.
fn new_size(arguments: &Args) -> PyResult<Option<usize>> {
    let Some(value) = arguments.some(1) else {
        return Ok(None);
    };
    let value = value.index()?;
    usize::try_from(value)
        .map(Some)
        .map_err(|_| value_error(&format!("negative size value {value}")))
}

// ---------------------------------------------------------------------------
// BytesIO
// ---------------------------------------------------------------------------

fn any_bytes(arguments: &Args) -> PyResult<&'static BytesState> {
    let file = arguments.get(0)?;
    let class = module(c"_io")
        .and_then(|core| core.dict_attribute(c"BytesIO"))
        .and_then(|class| class.as_type());
    if class.is_none_or(|class| !file.is_instance(class)) {
        return Err(type_error("descriptor requires a '_io.BytesIO' object"));
    }
    // SAFETY: only `new_bytes` creates instances of this type, and the object
    // stays on the callback's stack.
    Ok(unsafe { file.state::<BytesState>() })
}

fn bytes(arguments: &Args) -> PyResult<MutexGuard<'static, Memory<u8>>> {
    let state = guard(&any_bytes(arguments)?.0);
    if state.closed {
        drop(state);
        return Err(value_error("I/O operation on closed file."));
    }
    Ok(state)
}

callback!(new_bytes, |arguments| {
    let class = arguments
        .get(0)?
        .as_type()
        .ok_or_else(|| type_error("BytesIO.__new__ needs a class"))?;
    let memory = Memory::new(Newline::LineFeed);
    Ok(new_object(class, BytesState(Mutex::new(memory))).to_py())
});

callback!(fill_bytes, |arguments| {
    let mut memory = Memory::new(Newline::LineFeed);
    if let Some(initial) = arguments.some(1) {
        memory.data = initial.bytes_like()?;
    }
    *guard(&any_bytes(arguments)?.0) = memory;
    Ok(Py::None)
});

fn byte_line(memory: &mut Memory<u8>, limit: Option<usize>) -> Vec<u8> {
    let length = memory
        .rest()
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(usize::MAX, |index| index.saturating_add(1));
    memory.take(length.min(limit.unwrap_or(usize::MAX)))
}

callback!(bytes_read, |arguments| {
    let size = limit(arguments, 1)?;
    Ok(Py::Bytes(
        bytes(arguments)?.take(size.unwrap_or(usize::MAX)),
    ))
});

callback!(bytes_read_line, |arguments| {
    let size = limit(arguments, 1)?;
    Ok(Py::Bytes(byte_line(&mut *bytes(arguments)?, size)))
});

callback!(bytes_read_lines, |arguments| {
    let hint = limit(arguments, 1)?.filter(|hint| *hint > 0);
    let mut memory = bytes(arguments)?;
    let mut lines = Vec::new();
    let mut total = 0_usize;
    loop {
        let line = byte_line(&mut memory, None);
        if line.is_empty() || hint.is_some_and(|hint| total >= hint) {
            memory.position = memory.position.saturating_sub(line.len());
            return Ok(Py::List(lines));
        }
        total = total.saturating_add(line.len());
        lines.push(Py::Bytes(line));
    }
});

fn fill_buffer(arguments: &Args, name: &str) -> PyResult<Py> {
    arity(arguments, name, 1, 1)?;
    let target = arguments.get(1)?;
    if target.lookup(c"__setitem__")?.is_none() {
        return Err(type_error(&format!(
            "{name}() argument must be read-write bytes-like object, not {}",
            if target.is_none() {
                "None".to_owned()
            } else {
                target.type_name()
            }
        )));
    }
    let length = target.call_method(c"__len__", &[])?.index()?;
    let data = bytes(arguments)?.take(usize::try_from(length).unwrap_or(0));
    for (index, byte) in data.iter().enumerate() {
        target.call_method(
            c"__setitem__",
            &[position(index), Py::Int(i64::from(*byte))],
        )?;
    }
    Ok(position(data.len()))
}

callback!(bytes_read_into, |arguments| fill_buffer(
    arguments, "readinto"
));

callback!(bytes_read_into_once, |arguments| fill_buffer(
    arguments,
    "readinto1"
));

callback!(bytes_write, |arguments| {
    let data = arguments.get(1)?.bytes_like()?;
    bytes(arguments)?.write(&data);
    Ok(position(data.len()))
});

callback!(bytes_seek, |arguments| {
    let offset = arguments.get(1)?.index()?;
    let whence = arguments.optional(2).map_or(Ok(0), |value| value.index())?;
    let mut memory = bytes(arguments)?;
    let base = match whence {
        0 if offset < 0 => {
            drop(memory);
            return Err(value_error(&format!("negative seek value {offset}")));
        }
        0 => 0,
        1 => memory.position,
        2 => memory.data.len(),
        _ => {
            drop(memory);
            return Err(value_error(&format!(
                "invalid whence ({whence}, should be 0, 1 or 2)"
            )));
        }
    };
    let target = i64::try_from(base)
        .unwrap_or(i64::MAX)
        .saturating_add(offset);
    memory.position = usize::try_from(target).unwrap_or(0);
    Ok(position(memory.position))
});

callback!(bytes_tell, |arguments| Ok(position(
    bytes(arguments)?.position
)));

callback!(bytes_truncate, |arguments| {
    let size = new_size(arguments)?;
    let mut memory = bytes(arguments)?;
    let size = size.unwrap_or(memory.position);
    memory.data.truncate(size);
    Ok(position(size))
});

callback!(bytes_value, |arguments| Ok(Py::Bytes(
    bytes(arguments)?.data.clone()
)));

callback!(bytes_close, |arguments| {
    let mut memory = guard(&any_bytes(arguments)?.0);
    memory.closed = true;
    memory.data = Vec::new();
    Ok(Py::None)
});

callback!(bytes_check, |arguments| {
    drop(bytes(arguments)?);
    Ok(Py::None)
});

callback!(bytes_yes, |arguments| {
    drop(bytes(arguments)?);
    Ok(Py::Bool(true))
});

callback!(bytes_no, |arguments| {
    drop(bytes(arguments)?);
    Ok(Py::Bool(false))
});

callback!(bytes_enter, |arguments| {
    drop(bytes(arguments)?);
    Ok(arguments.get(0)?.to_py())
});

callback!(bytes_next, |arguments| {
    let line = byte_line(&mut *bytes(arguments)?, None);
    if line.is_empty() {
        return Err(raise_named(c"StopIteration", &[]));
    }
    Ok(Py::Bytes(line))
});

callback!(bytes_closed, |arguments| Ok(Py::Bool(
    guard(&any_bytes(arguments)?.0).closed
)));

// ---------------------------------------------------------------------------
// StringIO
// ---------------------------------------------------------------------------

fn any_string(arguments: &Args) -> PyResult<&'static TextState> {
    let file = arguments.get(0)?;
    let class = module(c"_io")
        .and_then(|core| core.dict_attribute(c"StringIO"))
        .and_then(|class| class.as_type());
    if class.is_none_or(|class| !file.is_instance(class)) {
        return Err(type_error("descriptor requires a '_io.StringIO' object"));
    }
    // SAFETY: only `new_string` creates instances of this type, and the object
    // stays on the callback's stack.
    Ok(unsafe { file.state::<TextState>() })
}

fn string(arguments: &Args) -> PyResult<MutexGuard<'static, Memory<u32>>> {
    let state = guard(&any_string(arguments)?.0);
    if state.closed {
        drop(state);
        return Err(value_error("I/O operation on closed file"));
    }
    Ok(state)
}

const LINE_FEED: u32 = 10;
const CARRIAGE_RETURN: u32 = 13;

/// Translate line ends on the way in, as `StringIO` does.
fn translate(newline: Newline, text: &[u8]) -> Vec<u32> {
    let points = code_points(text);
    match newline {
        Newline::Any | Newline::LineFeed => points.collect(),
        Newline::CarriageReturn => points
            .map(|value| {
                if value == LINE_FEED {
                    CARRIAGE_RETURN
                } else {
                    value
                }
            })
            .collect(),
        Newline::Both => {
            let mut output = Vec::new();
            for value in points {
                if value == LINE_FEED {
                    output.push(CARRIAGE_RETURN);
                }
                output.push(value);
            }
            output
        }
        Newline::Translate => {
            let mut output = Vec::new();
            let mut pending: VecDeque<u32> = points.collect();
            while let Some(value) = pending.pop_front() {
                if value == CARRIAGE_RETURN {
                    if pending.front() == Some(&LINE_FEED) {
                        pending.pop_front();
                    }
                    output.push(LINE_FEED);
                } else {
                    output.push(value);
                }
            }
            output
        }
    }
}

fn encoded(points: &[u32]) -> Py {
    let mut output = Vec::with_capacity(points.len());
    for value in points {
        push_code_point(&mut output, *value);
    }
    Py::Str(output)
}

callback!(new_string, |arguments| {
    let class = arguments
        .get(0)?
        .as_type()
        .ok_or_else(|| type_error("StringIO.__new__ needs a class"))?;
    let memory = Memory::new(Newline::LineFeed);
    Ok(new_object(class, TextState(Mutex::new(memory))).to_py())
});

callback!(fill_string, |arguments| {
    let newline = arguments
        .some(2)
        .map(|value| {
            value.str_bytes().ok_or_else(|| {
                type_error(&format!(
                    "newline must be str or None, not {}",
                    value.type_name()
                ))
            })
        })
        .transpose()?;
    let newline = Newline::parse(newline.as_deref()).ok_or_else(|| {
        value_error(&format!(
            "illegal newline value: '{}'",
            String::from_utf8_lossy(&newline.unwrap_or_default()).escape_default()
        ))
    })?;
    let mut memory = Memory::new(newline);
    if let Some(initial) = arguments.some(1) {
        let text = initial.str_bytes().ok_or_else(|| {
            type_error(&format!(
                "initial_value must be str or None, not {}",
                initial.type_name()
            ))
        })?;
        memory.data = translate(newline, &text);
    }
    *guard(&any_string(arguments)?.0) = memory;
    Ok(Py::None)
});

fn text_line(memory: &mut Memory<u32>, limit: Option<usize>) -> Vec<u32> {
    let rest = memory.rest();
    let after = |index: usize| rest.get(index.saturating_add(1)).copied();
    let length = rest
        .iter()
        .enumerate()
        .find_map(|(index, value)| {
            let extra = match (memory.newline, *value) {
                (Newline::Any | Newline::Both, CARRIAGE_RETURN)
                    if after(index) == Some(LINE_FEED) =>
                {
                    2
                }
                (Newline::Any, CARRIAGE_RETURN | LINE_FEED)
                | (Newline::Translate | Newline::LineFeed, LINE_FEED)
                | (Newline::CarriageReturn, CARRIAGE_RETURN) => 1,
                _ => return None,
            };
            Some(index.saturating_add(extra))
        })
        .unwrap_or(usize::MAX);
    memory.take(length.min(limit.unwrap_or(usize::MAX)))
}

callback!(string_read, |arguments| {
    let size = limit(arguments, 1)?;
    Ok(encoded(
        &string(arguments)?.take(size.unwrap_or(usize::MAX)),
    ))
});

callback!(string_read_line, |arguments| {
    let size = limit(arguments, 1)?;
    Ok(encoded(&text_line(&mut *string(arguments)?, size)))
});

callback!(string_read_lines, |arguments| {
    let hint = limit(arguments, 1)?.filter(|hint| *hint > 0);
    let mut memory = string(arguments)?;
    let mut lines = Vec::new();
    let mut total = 0_usize;
    loop {
        let line = text_line(&mut memory, None);
        if line.is_empty() || hint.is_some_and(|hint| total > hint) {
            memory.position = memory.position.saturating_sub(line.len());
            return Ok(Py::List(lines));
        }
        total = total.saturating_add(line.len());
        lines.push(encoded(&line));
    }
});

callback!(string_write, |arguments| {
    let value = arguments.get(1)?;
    let text = value.str_bytes().ok_or_else(|| {
        type_error(&format!(
            "string argument expected, got '{}'",
            value.type_name()
        ))
    })?;
    let mut memory = string(arguments)?;
    let translated = translate(memory.newline, &text);
    memory.write(&translated);
    Ok(position(super::codec::character_count(&text)))
});

callback!(string_seek, |arguments| {
    let offset = arguments.get(1)?.index()?;
    let whence = arguments.optional(2).map_or(Ok(0), |value| value.index())?;
    let mut memory = string(arguments)?;
    let failure = match whence {
        0 if offset < 0 => value_error(&format!("Negative seek position {offset}")),
        1 | 2 if offset != 0 => raise_named(
            c"OSError",
            &[Py::from("Can't do nonzero cur-relative seeks")],
        ),
        0..=2 => {
            memory.position = match whence {
                0 => usize::try_from(offset).unwrap_or(0),
                1 => memory.position,
                _ => memory.data.len(),
            };
            return Ok(position(memory.position));
        }
        _ => value_error(&format!("Invalid whence ({whence}, should be 0, 1 or 2)")),
    };
    drop(memory);
    Err(failure)
});

callback!(string_newline, |arguments| {
    let newline = string(arguments)?.newline;
    Ok(newline.text().map_or(Py::None, Py::from))
});

callback!(string_tell, |arguments| Ok(position(
    string(arguments)?.position
)));

callback!(string_truncate, |arguments| {
    let size = new_size(arguments)?;
    let mut memory = string(arguments)?;
    let size = size.unwrap_or(memory.position);
    memory.data.truncate(size);
    Ok(position(size))
});

callback!(string_value, |arguments| Ok(encoded(
    &string(arguments)?.data
)));

callback!(string_close, |arguments| {
    let mut memory = guard(&any_string(arguments)?.0);
    memory.closed = true;
    memory.data = Vec::new();
    Ok(Py::None)
});

callback!(string_check, |arguments| {
    drop(string(arguments)?);
    Ok(Py::None)
});

callback!(string_yes, |arguments| {
    drop(string(arguments)?);
    Ok(Py::Bool(true))
});

callback!(string_no, |arguments| {
    drop(string(arguments)?);
    Ok(Py::Bool(false))
});

callback!(string_none, |_| Ok(Py::None));

callback!(string_enter, |arguments| {
    drop(string(arguments)?);
    Ok(arguments.get(0)?.to_py())
});

callback!(string_next, |arguments| {
    let line = text_line(&mut *string(arguments)?, None);
    if line.is_empty() {
        return Err(raise_named(c"StopIteration", &[]));
    }
    Ok(encoded(&line))
});

callback!(string_closed, |arguments| Ok(Py::Bool(
    guard(&any_string(arguments)?.0).closed
)));
