//! `open()`, the classes of the `_io` module, and the standard streams.
use std::ffi::{CStr, c_char, c_int};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use kipferl_pocketpy_sys as ffi;

use super::codec::{Encoding, Errors};
use super::filesystem_core::{c_integer, path_argument, settle};
use super::os_error::{raise_decode, raise_encode, raise_errno, raise_unsupported, strerror};
use super::py_api::{
    Args, Error, Kept, Obj, Py, PyResult, Raised, attempt, bind, callback, collect, drop_state,
    is_subclass, method, module, new_module, new_object, new_type, object_type, property,
    property_with_setter, raise, raise_named, set_console, type_error, type_object, value_error,
};
use super::signal;
use super::stream::{
    self, Access, BUFFER_SIZE, ByteStream, Fail, Shared, Target, console, last_error, lock,
    read_descriptor, write_descriptor,
};
use super::text_stream::{Newline, TextFail, TextState};
use crate::native::predefined_type;

#[derive(Clone, Copy)]
struct Types {
    raw: ffi::py_Type,
    reader: ffi::py_Type,
    writer: ffi::py_Type,
    random: ffi::py_Type,
    text: ffi::py_Type,
}

static TYPES: OnceLock<Types> = OnceLock::new();
static STANDARD_INPUT: OnceLock<Shared> = OnceLock::new();

/// Python state of `FileIO` and the buffered classes.
struct BinaryFile {
    stream: Shared,
    raw: bool,
}

/// Python state of `TextIOWrapper`.
struct TextFile {
    stream: Shared,
    text: Mutex<TextState>,
    encoding_name: Mutex<String>,
    errors_name: Mutex<String>,
    detached: Mutex<bool>,
}

fn guard<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn register() {
    let io = new_module(c"_io");
    let base = new_type(io, c"_IOBase", object_type(), None);
    let raw_base = new_type(io, c"_RawIOBase", base, None);
    let buffered_base = new_type(io, c"_BufferedIOBase", base, None);
    let text_base = new_type(io, c"_TextIOBase", base, None);
    for abstract_type in [base, raw_base, buffered_base, text_base] {
        let class = type_object(abstract_type);
        bind(class, c"__new__(cls, *args, **kwargs)", new_abstract);
        bind(class, c"__init__(self, *args, **kwargs)", accept);
    }
    let binary = |name, base| new_type(io, name, base, Some(drop_state::<BinaryFile>));
    let raw = binary(c"FileIO", raw_base);
    let reader = binary(c"BufferedReader", buffered_base);
    let writer = binary(c"BufferedWriter", buffered_base);
    let random = binary(c"BufferedRandom", buffered_base);
    let text = new_type(
        io,
        c"TextIOWrapper",
        text_base,
        Some(drop_state::<TextFile>),
    );
    let _ = TYPES.set(Types {
        raw,
        reader,
        writer,
        random,
        text,
    });
    new_type(
        io,
        c"UnsupportedOperation",
        predefined_type(ffi::py_PredefinedType_tp_OSError),
        None,
    );
    for (name, value) in [
        (c"DEFAULT_BUFFER_SIZE", BUFFER_SIZE),
        (c"SEEK_SET", 0),
        (c"SEEK_CUR", 1),
        (c"SEEK_END", 2),
    ] {
        let _ = io.set_dict(name, &Py::Int(i64::try_from(value).unwrap_or(0)));
    }
    for value_type in [raw, reader, writer, random] {
        bind_binary(value_type);
    }
    bind_text(text);
    let signature = c"open(file, mode='r', buffering=-1, encoding=None, errors=None, newline=None, closefd=True, opener=None)";
    bind(io, signature, open);
    if let (Some(builtins), Some(open)) = (module(c"builtins"), io.dict_attribute(c"open")) {
        let _ = builtins.set_dict(c"open", &open.to_py());
        bind(
            builtins,
            c"print(*args, sep=' ', end='\\n', file=None, flush=False)",
            print,
        );
        method_like_function(builtins, c"input", input);
    }
    // SAFETY: the handler only touches process-wide state that outlives every
    // Rust and Python value.
    unsafe { libc::atexit(finish_streams) };
}

pub fn method_like_function(target: Obj, name: &'static CStr, callback: crate::native::Callback) {
    // SAFETY: the module is live, the name static, and the callback uses the
    // engine's ABI.
    unsafe { ffi::py_bindfunc(target.raw(), name.as_ptr(), Some(callback)) };
}

fn bind_binary(value_type: ffi::py_Type) {
    let class = type_object(value_type);
    bind(class, c"__new__(cls, *args, **kwargs)", new_binary);
    bind(class, c"__init__(self, *args, **kwargs)", accept);
    let methods: &[(&CStr, crate::native::Callback)] = &[
        (c"read", binary_read),
        (c"read1", binary_read_one),
        (c"readall", binary_read_all),
        (c"peek", binary_peek),
        (c"readinto", binary_read_into),
        (c"readinto1", binary_read_into),
        (c"readline", binary_read_line),
        (c"readlines", read_lines),
        (c"write", binary_write),
        (c"writelines", write_lines),
        (c"flush", binary_flush),
        (c"seek", binary_seek),
        (c"tell", binary_tell),
        (c"truncate", binary_truncate),
        (c"close", binary_close),
        (c"detach", binary_detach),
        (c"fileno", binary_descriptor),
        (c"isatty", binary_is_terminal),
        (c"readable", binary_readable),
        (c"writable", binary_writable),
        (c"seekable", binary_seekable),
        (c"__enter__", binary_enter),
        (c"__exit__", exit),
        (c"__iter__", binary_enter),
        (c"__next__", binary_next),
        (c"__repr__", binary_repr),
    ];
    for (name, callback) in methods {
        method(value_type, name, *callback);
    }
    property(value_type, c"closed", binary_closed);
    property(value_type, c"raw", binary_raw);
    property(value_type, c"closefd", binary_close_fd);
}

fn bind_text(value_type: ffi::py_Type) {
    let class = type_object(value_type);
    bind(
        class,
        c"__new__(cls, buffer, encoding=None, errors=None, newline=None, line_buffering=False, write_through=False)",
        new_text,
    );
    bind(class, c"__init__(self, *args, **kwargs)", accept);
    bind(
        class,
        c"reconfigure(self, *, encoding=None, errors=None, newline=0, line_buffering=None, write_through=None)",
        text_reconfigure,
    );
    let methods: &[(&CStr, crate::native::Callback)] = &[
        (c"read", text_read),
        (c"readline", text_read_line),
        (c"readlines", read_lines),
        (c"write", text_write),
        (c"writelines", write_lines),
        (c"flush", text_flush),
        (c"seek", text_seek),
        (c"tell", text_tell),
        (c"truncate", text_truncate),
        (c"close", text_close),
        (c"detach", text_detach),
        (c"fileno", text_descriptor),
        (c"isatty", text_is_terminal),
        (c"readable", text_readable),
        (c"writable", text_writable),
        (c"seekable", text_seekable),
        (c"__enter__", text_enter),
        (c"__exit__", exit),
        (c"__iter__", text_enter),
        (c"__next__", text_next),
        (c"__repr__", text_repr),
    ];
    for (name, callback) in methods {
        method(value_type, name, *callback);
    }
    property(value_type, c"closed", text_closed);
    property(value_type, c"buffer", text_buffer);
    property(value_type, c"encoding", text_encoding);
    property(value_type, c"errors", text_errors);
    property(value_type, c"newlines", text_newlines);
    property(value_type, c"line_buffering", text_line_buffering);
    property(value_type, c"write_through", text_write_through);
    property_with_setter(value_type, c"_CHUNK_SIZE", chunk_size, accept);
}

// Instances of file classes that a program derives from the abstract bases.
callback!(new_abstract, |arguments| {
    let class = arguments
        .get(0)?
        .as_type()
        .ok_or_else(|| type_error("__new__ needs a class"))?;
    Ok(new_object(class, ()).to_py())
});

callback!(pub accept, |_| Ok(Py::None));
callback!(chunk_size, |_| Ok(size(BUFFER_SIZE)));

// ---------------------------------------------------------------------------
// Running stream operations
// ---------------------------------------------------------------------------

fn size(value: usize) -> Py {
    Py::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

fn raise_fail(fail: Fail) -> Raised {
    match fail {
        Fail::Os(errno) => raise_errno(errno, None, None),
        Fail::Interrupted => raise_errno(libc::EINTR, None, None),
        Fail::NeedMore => raise(Error::Runtime, "a stream object did not return its data"),
    }
}

/// Run an operation, with signal handlers in between when it is interrupted.
pub fn run<T>(
    stream: &Shared,
    mut operation: impl FnMut(&mut ByteStream) -> Result<T, Fail>,
) -> PyResult<T> {
    loop {
        // The lock must end before Python code runs.
        let result = operation(&mut lock(stream));
        match result {
            Ok(value) => return Ok(value),
            Err(Fail::Interrupted) => signal::run_pending()?,
            Err(fail) => return Err(raise_fail(fail)),
        }
    }
}

/// Like `run`, for text that may come from a Python object.
fn run_text<T>(
    file: Obj,
    state: &TextFile,
    mut operation: impl FnMut(&mut ByteStream, &mut TextState) -> Result<T, TextFail>,
) -> PyResult<T> {
    loop {
        let result = operation(&mut lock(&state.stream), &mut guard(&state.text));
        match result {
            Ok(value) => return Ok(value),
            Err(TextFail::Stream(Fail::Interrupted)) => signal::run_pending()?,
            Err(TextFail::Stream(Fail::NeedMore)) => {
                let source = Kept::new(source_object(file)?);
                let read = match source.get().lookup(c"read1")? {
                    Some(read) => read,
                    None => source.get().attribute(c"read")?,
                };
                let chunk = read.call(&[size(BUFFER_SIZE)])?;
                let data = if chunk.is_none() {
                    Vec::new()
                } else {
                    chunk.bytes_like()?
                };
                lock(&state.stream).feed(&data);
            }
            Err(TextFail::Stream(fail)) => return Err(raise_fail(fail)),
            Err(TextFail::Decode(error, input)) => return Err(raise_decode(&error, input)),
            Err(TextFail::Encode(error, input)) => return Err(raise_encode(&error, &input)),
        }
    }
}

fn source_object(file: Obj) -> PyResult<Obj> {
    file.dict_attribute(c"_kipferl_buffer")
        .ok_or_else(|| value_error("underlying buffer has been detached"))
}

fn binary(arguments: &Args) -> PyResult<&'static BinaryFile> {
    let file = arguments.get(0)?;
    if !is_binary(file) {
        return Err(type_error("descriptor requires a binary file object"));
    }
    // SAFETY: the check above establishes the type, and only `new_object`
    // creates instances of these types. The object stays on the callback's
    // stack for the whole call.
    Ok(unsafe { file.state::<BinaryFile>() })
}

fn is_binary(file: Obj) -> bool {
    TYPES.get().is_some_and(|types| {
        [types.raw, types.reader, types.writer, types.random]
            .iter()
            .any(|value_type| is_subclass(file.type_id(), *value_type))
    })
}

fn is_text(file: Obj) -> bool {
    TYPES
        .get()
        .is_some_and(|types| is_subclass(file.type_id(), types.text))
}

fn text_state(file: Obj) -> PyResult<&'static TextFile> {
    if !is_text(file) {
        return Err(type_error("descriptor requires a text file object"));
    }
    // SAFETY: as in `binary`.
    let state = unsafe { file.state::<TextFile>() };
    if *guard(&state.detached) {
        return Err(value_error("underlying buffer has been detached"));
    }
    Ok(state)
}

fn text(arguments: &Args) -> PyResult<&'static TextFile> {
    text_state(arguments.get(0)?)
}

fn open_text(arguments: &Args) -> PyResult<&'static TextFile> {
    let state = text(arguments)?;
    if is_closed(arguments.get(0)?, state)? {
        return Err(value_error("I/O operation on closed file."));
    }
    Ok(state)
}

fn is_closed(file: Obj, state: &TextFile) -> PyResult<bool> {
    let stream = lock(&state.stream);
    if stream.target != Target::Object || stream.closed {
        return Ok(stream.closed);
    }
    drop(stream);
    source_object(file)?
        .lookup(c"closed")?
        .map_or(Ok(false), |closed| closed.truthy())
}

/// A size argument: absent, `None` and negative numbers mean "everything".
pub fn limit(arguments: &Args, index: usize) -> PyResult<Option<usize>> {
    match arguments.some(index) {
        None => Ok(None),
        Some(value) => {
            let value = attempt(predefined_type(ffi::py_PredefinedType_tp_TypeError), || {
                value.index()
            })?
            .ok_or_else(|| {
                type_error(&format!(
                    "argument should be integer or None, not '{}'",
                    value.type_name()
                ))
            })?;
            Ok(usize::try_from(value).ok())
        }
    }
}

// ---------------------------------------------------------------------------
// open()
// ---------------------------------------------------------------------------

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is one independent letter of the mode string."
)]
struct Mode {
    access: Access,
    create: bool,
    truncate: bool,
    exclusive: bool,
    update: bool,
    binary: bool,
}

fn parse_mode(mode: &str) -> PyResult<Mode> {
    let invalid = || value_error(&format!("invalid mode: '{mode}'"));
    let has = |wanted: char| mode.contains(wanted);
    for (index, character) in mode.char_indices() {
        let repeated = mode
            .char_indices()
            .any(|(other, value)| other != index && value == character);
        if repeated || !"axrwb+t".contains(character) {
            return Err(invalid());
        }
    }
    if has('t') && has('b') {
        return Err(value_error("can't have text and binary mode at once"));
    }
    if mode.is_empty() {
        return Err(value_error(
            "Must have exactly one of create/read/write/append mode and at most one plus",
        ));
    }
    if ['x', 'r', 'w', 'a']
        .iter()
        .filter(|kind| has(**kind))
        .count()
        != 1
    {
        return Err(value_error(
            "must have exactly one of create/read/write/append mode",
        ));
    }
    Ok(Mode {
        access: Access {
            read: has('r') || has('+'),
            write: !has('r') || has('+'),
            append: has('a'),
        },
        create: !has('r'),
        truncate: has('w'),
        exclusive: has('x'),
        update: has('+'),
        binary: has('b'),
    })
}

impl Mode {
    const fn flags(&self) -> c_int {
        let access = match (self.access.read, self.access.write) {
            (true, true) => libc::O_RDWR,
            (false, true) => libc::O_WRONLY,
            _ => libc::O_RDONLY,
        };
        access
            | libc::O_CLOEXEC
            | if self.create { libc::O_CREAT } else { 0 }
            | if self.truncate { libc::O_TRUNC } else { 0 }
            | if self.exclusive { libc::O_EXCL } else { 0 }
            | if self.access.append {
                libc::O_APPEND
            } else {
                0
            }
    }

    /// The `mode` attribute of the raw file.
    const fn raw_name(&self) -> &'static str {
        match (self.exclusive, self.access.append, self.update) {
            (true, _, false) => "xb",
            (true, _, true) => "xb+",
            (_, true, false) => "ab",
            (_, true, true) => "ab+",
            (_, _, true) => "rb+",
            _ if self.access.read => "rb",
            _ => "wb",
        }
    }
}

callback!(open, |arguments| {
    let mode_name = arguments
        .get(1)?
        .string()
        .ok_or_else(|| type_error("open() argument 'mode' must be str"))?;
    let buffering = arguments.get(2)?.index()?;
    let mode = parse_mode(&mode_name)?;
    let text_option = |index: usize| arguments.some(index);
    if mode.binary {
        for (index, message) in [
            (3, "binary mode doesn't take an encoding argument"),
            (4, "binary mode doesn't take an errors argument"),
            (5, "binary mode doesn't take a newline argument"),
        ] {
            if text_option(index).is_some() {
                return Err(value_error(message));
            }
        }
        if buffering == 0 {
            let (stream, name) = open_stream(arguments, &mode, 0)?;
            return Ok(raw_object(&stream, &name, mode.raw_name())?.to_py());
        }
    } else if buffering == 0 {
        return Err(value_error("can't have unbuffered text I/O"));
    }
    if buffering < -1 {
        return Err(value_error("invalid buffering size"));
    }
    let options = if mode.binary {
        None
    } else {
        Some(TextOptions::parse(
            text_option(3),
            text_option(4),
            text_option(5),
            None,
        )?)
    };
    let capacity = usize::try_from(buffering)
        .ok()
        .filter(|size| *size > 1)
        .unwrap_or(BUFFER_SIZE);
    let (stream, name) = open_stream(arguments, &mode, capacity)?;
    let Some(mut options) = options else {
        let object = buffered_object(&stream, mode.access)?;
        object.set_dict(c"name", &name)?;
        object.set_dict(c"mode", &Py::from(mode.raw_name()))?;
        return Ok(object.to_py());
    };
    let descriptor = lock(&stream).fd;
    let fresh = lock(&stream).tell().unwrap_or(0) == 0;
    options.line_buffering = buffering == 1 || (buffering == -1 && is_terminal(descriptor));
    let object = text_object(types()?.text, stream, options, fresh)?;
    object.set_dict(c"name", &name)?;
    object.set_dict(c"mode", &Py::from(mode_name))?;
    Ok(object.to_py())
});

fn types() -> PyResult<Types> {
    TYPES
        .get()
        .copied()
        .ok_or_else(|| raise(Error::Runtime, "the _io module is not initialized"))
}

pub fn is_terminal(fd: c_int) -> bool {
    // SAFETY: `isatty` only takes an integer.
    unsafe { libc::isatty(fd) == 1 }
}

/// Open the descriptor behind a file and return its stream and `name`.
fn open_stream(arguments: &Args, mode: &Mode, capacity: usize) -> PyResult<(Shared, Py)> {
    let file = arguments.get(0)?;
    let close_fd = arguments.get(6)?.truthy()?;
    let opener = arguments.some(7);
    if file.value().integer().is_some() || file.value().boolean().is_some() {
        let descriptor = c_integer(file)?;
        if descriptor < 0 {
            return Err(value_error("negative file descriptor"));
        }
        check_file(descriptor, file.to_py())?;
        let stream = ByteStream::open(descriptor, Target::Descriptor, mode.access, capacity);
        lock(&stream).close_fd = close_fd;
        return Ok((stream, file.to_py()));
    }
    let path = path_argument(file)?;
    if !close_fd {
        return Err(value_error("Cannot use closefd=False with file name"));
    }
    let name = path.c_string()?;
    settle(&name);
    let descriptor = if let Some(opener) = opener {
        let flags = Py::Int(i64::from(mode.flags()));
        let descriptor = opener.call(&[path.shown(), flags])?;
        let descriptor = attempt(predefined_type(ffi::py_PredefinedType_tp_TypeError), || {
            c_integer(descriptor)
        })?
        .ok_or_else(|| type_error("expected integer from opener"))?;
        if descriptor < 0 {
            return Err(value_error(&format!("opener returned {descriptor}")));
        }
        // SAFETY: `fcntl` with F_SETFD only takes integers.
        unsafe { libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC) };
        descriptor
    } else {
        open_descriptor(&name, mode.flags(), 0o666).map_err(|error| match error {
            Fail::Os(errno) => path.error(errno),
            _ => Raised,
        })?
    };
    if let Err(raised) = check_file(descriptor, path.shown()) {
        // SAFETY: this function opened the descriptor and nobody else uses it.
        unsafe { libc::close(descriptor) };
        return Err(raised);
    }
    let stream = ByteStream::open(descriptor, Target::Descriptor, mode.access, capacity);
    if mode.access.append {
        let _ = lock(&stream).seek(0, libc::SEEK_END);
    }
    Ok((stream, path.shown()))
}

fn check_file(descriptor: c_int, name: Py) -> PyResult<()> {
    match stream::file_status(descriptor) {
        None => Err(raise_errno(last_error(), None, None)),
        Some(status) if status.st_mode & libc::S_IFMT == libc::S_IFDIR => {
            Err(raise_errno(libc::EISDIR, Some(name), None))
        }
        Some(_) => Ok(()),
    }
}

/// `open(2)`. `Fail::Interrupted` means a signal handler raised an exception.
pub fn open_descriptor(name: &CStr, flags: c_int, mode: libc::c_uint) -> Result<c_int, Fail> {
    let mut collected = false;
    loop {
        // SAFETY: the path is NUL-terminated and the mode matches the variadic
        // argument that `open` reads when it creates a file.
        let descriptor = unsafe { libc::open(name.as_ptr(), flags, mode) };
        if descriptor >= 0 {
            return Ok(descriptor);
        }
        match last_error() {
            libc::EINTR => signal::run_pending().map_err(|_| Fail::Interrupted)?,
            // Abandoned files keep their descriptors until the next garbage
            // collection, which CPython closes at once.
            libc::EMFILE | libc::ENFILE if !collected => {
                collected = true;
                collect();
            }
            errno => return Err(Fail::Os(errno)),
        }
    }
}

fn raw_object(stream: &Shared, name: &Py, mode: &str) -> PyResult<Obj> {
    let object = new_object(
        types()?.raw,
        BinaryFile {
            stream: stream.clone(),
            raw: true,
        },
    );
    object.set_dict(c"name", name)?;
    object.set_dict(c"mode", &Py::from(mode))?;
    Ok(object)
}

fn buffered_object(stream: &Shared, access: Access) -> PyResult<Obj> {
    let types = types()?;
    let value_type = match (access.read, access.write) {
        (true, true) => types.random,
        (false, _) => types.writer,
        _ => types.reader,
    };
    Ok(new_object(
        value_type,
        BinaryFile {
            stream: stream.clone(),
            raw: false,
        },
    ))
}

struct TextOptions {
    encoding: Encoding,
    encoding_name: String,
    errors: Errors,
    errors_name: String,
    newline: Newline,
    line_buffering: bool,
    write_through: bool,
}

pub fn parse_encoding(name: &str) -> PyResult<Encoding> {
    Encoding::parse(name).ok_or_else(|| raise(Error::Lookup, &format!("unknown encoding: {name}")))
}

pub fn parse_errors(name: &str) -> PyResult<Errors> {
    Errors::parse(name).ok_or_else(|| {
        raise(
            Error::Lookup,
            &format!("unknown error handler name '{name}'"),
        )
    })
}

impl TextOptions {
    fn parse(
        encoding: Option<Obj>,
        errors: Option<Obj>,
        newline: Option<Obj>,
        previous: Option<&str>,
    ) -> PyResult<Self> {
        let string = |value: Option<Obj>, name: &str| {
            value
                .map(|value| {
                    value.string().ok_or_else(|| {
                        type_error(&format!(
                            "{name} must be str or None, not {}",
                            value.type_name()
                        ))
                    })
                })
                .transpose()
        };
        // "locale" names the current locale's encoding, which is UTF-8 here.
        let encoding_name = string(encoding, "encoding")?
            .filter(|name| name != "locale")
            .unwrap_or_else(|| previous.unwrap_or("UTF-8").to_owned());
        let errors_name = string(errors, "errors")?.unwrap_or_else(|| "strict".to_owned());
        let newline = string(newline, "newline")?;
        let parsed = Newline::parse(newline.as_ref().map(String::as_bytes)).ok_or_else(|| {
            value_error(&format!(
                "illegal newline value: {}",
                newline.unwrap_or_default().escape_default()
            ))
        })?;
        Ok(Self {
            encoding: parse_encoding(&encoding_name)?,
            encoding_name,
            errors: parse_errors(&errors_name)?,
            errors_name,
            newline: parsed,
            line_buffering: false,
            write_through: false,
        })
    }
}

fn text_object(
    class: ffi::py_Type,
    stream: Shared,
    options: TextOptions,
    fresh: bool,
) -> PyResult<Obj> {
    let mut text = TextState::new(options.encoding, options.errors, options.newline);
    text.line_buffering = options.line_buffering;
    text.write_through = options.write_through;
    if !fresh {
        text.skip_mark();
    }
    if !is_subclass(class, types()?.text) {
        return Err(type_error(
            "TextIOWrapper.__new__ needs a subclass of TextIOWrapper",
        ));
    }
    Ok(new_object(
        class,
        TextFile {
            stream,
            text: Mutex::new(text),
            encoding_name: Mutex::new(options.encoding_name),
            errors_name: Mutex::new(options.errors_name),
            detached: Mutex::new(false),
        },
    ))
}

callback!(new_text, |arguments| {
    let class = arguments
        .get(0)?
        .as_type()
        .ok_or_else(|| type_error("TextIOWrapper.__new__ needs a class"))?;
    let buffer = arguments.get(1)?;
    let mut options = TextOptions::parse(
        arguments.some(2),
        arguments.some(3),
        arguments.some(4),
        None,
    )?;
    options.line_buffering = arguments.get(5)?.truthy()?;
    options.write_through = arguments.get(6)?.truthy()?;
    let stream = if is_binary(buffer) {
        // SAFETY: `is_binary` establishes the type of the state.
        unsafe { buffer.state::<BinaryFile>() }.stream.clone()
    } else {
        // Ask now, so that an unsuitable object fails here and not later.
        let ask = |name| -> PyResult<bool> { buffer.call_method(name, &[])?.truthy() };
        let access = Access {
            read: ask(c"readable")?,
            write: ask(c"writable")?,
            append: false,
        };
        ByteStream::open(-1, Target::Object, access, 0)
    };
    let fresh = lock(&stream).target == Target::Object || lock(&stream).tell().unwrap_or(0) == 0;
    // `name` may be a property, and Python code may collect garbage.
    let object = Kept::new(text_object(class, stream, options, fresh)?);
    object.get().set_dict(c"_kipferl_buffer", &buffer.to_py())?;
    if let Some(name) = buffer.lookup(c"name")? {
        object.get().set_dict(c"name", &name.to_py())?;
    }
    Ok(object.get().to_py())
});

callback!(new_binary, |arguments| {
    let class = arguments.get(0)?;
    let given = arguments.get(1)?.sequence().unwrap_or_default();
    let types = types()?;
    let source = *given
        .first()
        .ok_or_else(|| type_error("a binary file needs a file or raw stream"))?;
    if class
        .as_type()
        .is_some_and(|class| is_subclass(class, types.raw))
    {
        // FileIO(file, mode='r', closefd=True, opener=None) is open() without
        // a buffer.
        let named = arguments.get(2)?;
        let option = |index: usize, name: &str, default: Py| -> PyResult<Py> {
            if let Some(value) = given.get(index) {
                return Ok(value.to_py());
            }
            Ok(named
                .lookup(c"get")?
                .map(|get| get.call(&[Py::from(name), default]))
                .transpose()?
                .map_or(Py::None, Obj::to_py))
        };
        let mode = match option(1, "mode", Py::from("r"))? {
            Py::Obj(mode) => mode.string().unwrap_or_default(),
            _ => "r".to_owned(),
        };
        let mode = if mode.contains('b') {
            mode
        } else {
            format!("{mode}b")
        };
        let open = module(c"_io")
            .and_then(|io| io.dict_attribute(c"open"))
            .ok_or_else(|| raise(Error::Runtime, "open is unavailable"))?;
        return Ok(open
            .call(&[
                source.to_py(),
                Py::from(mode),
                Py::Int(0),
                Py::None,
                Py::None,
                Py::None,
                option(2, "closefd", Py::Bool(true))?,
                option(3, "opener", Py::None)?,
            ])?
            .to_py());
    }
    if !is_binary(source) {
        return Err(raise(
            Error::NotImplemented,
            &format!(
                "Kipferl supports buffered classes only over io.FileIO, not over '{}'",
                source.type_name()
            ),
        ));
    }
    // SAFETY: `is_binary` establishes the type of the state.
    let stream = unsafe { source.state::<BinaryFile>() }.stream.clone();
    let capacity = given
        .get(1)
        .map_or(Ok(None), |value| value.index().map(Some))?;
    lock(&stream).capacity = capacity
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or(BUFFER_SIZE);
    let object = new_object(
        class.as_type().unwrap_or(types.reader),
        BinaryFile { stream, raw: false },
    );
    if let Some(name) = source.dict_attribute(c"name") {
        object.set_dict(c"name", &name.to_py())?;
    }
    Ok(object.to_py())
});

// ---------------------------------------------------------------------------
// Binary files
// ---------------------------------------------------------------------------

/// The state of an open binary file, for an operation called `verb`.
fn open_binary(arguments: &Args, verb: &str) -> PyResult<&'static BinaryFile> {
    let file = binary(arguments)?;
    if lock(&file.stream).closed {
        return Err(value_error(&if file.raw {
            "I/O operation on closed file".to_owned()
        } else if verb == "write" {
            "write to closed file".to_owned()
        } else {
            format!("{verb} of closed file")
        }));
    }
    Ok(file)
}

fn for_reading(arguments: &Args, verb: &str) -> PyResult<&'static BinaryFile> {
    let file = open_binary(arguments, verb)?;
    if lock(&file.stream).access.read {
        Ok(file)
    } else if file.raw {
        Err(raise_unsupported("File not open for reading"))
    } else {
        Err(raise_unsupported("read"))
    }
}

/// One system call on the descriptor, repeated when interrupted.
fn raw_call<T>(mut operation: impl FnMut() -> Result<T, Fail>) -> PyResult<T> {
    loop {
        match operation() {
            Err(Fail::Interrupted) => signal::run_pending()?,
            Err(fail) => return Err(raise_fail(fail)),
            Ok(value) => return Ok(value),
        }
    }
}

fn read_binary(file: &BinaryFile, limit: Option<usize>) -> PyResult<Vec<u8>> {
    if file.raw
        && let Some(limit) = limit
    {
        let descriptor = lock(&file.stream).fd;
        return raw_call(|| read_descriptor(descriptor, limit));
    }
    match limit {
        None => {
            run(&file.stream, ByteStream::fill_all)?;
            Ok(lock(&file.stream).take(usize::MAX))
        }
        Some(limit) => {
            run(&file.stream, |stream| stream.fill_to(limit))?;
            Ok(lock(&file.stream).take(limit))
        }
    }
}

callback!(binary_read, |arguments| {
    let file = for_reading(arguments, "read")?;
    read_binary(file, limit(arguments, 1)?).map(Py::Bytes)
});

callback!(binary_read_all, |arguments| {
    read_binary(for_reading(arguments, "read")?, None).map(Py::Bytes)
});

callback!(binary_read_one, |arguments| {
    let file = for_reading(arguments, "read")?;
    read_available(file, limit(arguments, 1)?.unwrap_or(BUFFER_SIZE)).map(Py::Bytes)
});

/// Data that is there already, or the result of one system call.
fn read_available(file: &BinaryFile, limit: usize) -> PyResult<Vec<u8>> {
    if limit > 0 {
        run(&file.stream, |stream| {
            if stream.unread().is_empty() {
                stream.flush()?;
                stream.fill()?;
            }
            Ok(())
        })?;
    }
    Ok(lock(&file.stream).take(limit))
}

callback!(binary_peek, |arguments| {
    let file = for_reading(arguments, "peek")?;
    run(&file.stream, |stream| {
        if stream.unread().is_empty() {
            stream.flush()?;
            stream.fill()?;
        }
        Ok(stream.unread().to_vec())
    })
    .map(Py::Bytes)
});

callback!(binary_read_into, |arguments| {
    let file = for_reading(arguments, "read")?;
    let target = arguments.get(1)?;
    let length = target.call_method(c"__len__", &[])?.index()?;
    let data = read_available(file, usize::try_from(length).unwrap_or(0))?;
    for (index, byte) in data.iter().enumerate() {
        target.call_method(c"__setitem__", &[size(index), Py::Int(i64::from(*byte))])?;
    }
    Ok(size(data.len()))
});

callback!(binary_read_line, |arguments| {
    let file = for_reading(arguments, "readline")?;
    let limit = limit(arguments, 1)?;
    run(&file.stream, |stream| stream.read_line(limit)).map(Py::Bytes)
});

callback!(binary_next, |arguments| {
    let file = for_reading(arguments, "readline")?;
    let line = run(&file.stream, |stream| stream.read_line(None))?;
    if line.is_empty() {
        return Err(raise_named(c"StopIteration", &[]));
    }
    Ok(Py::Bytes(line))
});

callback!(binary_write, |arguments| {
    let file = open_binary(arguments, "write")?;
    if !lock(&file.stream).access.write {
        return Err(raise_unsupported(if file.raw {
            "File not open for writing"
        } else {
            "write"
        }));
    }
    let data = arguments.get(1)?.bytes_like()?;
    if file.raw {
        let descriptor = lock(&file.stream).fd;
        return raw_call(|| write_descriptor(descriptor, &data)).map(size);
    }
    run(&file.stream, |stream| stream.push(&data))?;
    run(&file.stream, ByteStream::write_out)?;
    Ok(size(data.len()))
});

callback!(binary_flush, |arguments| {
    let file = open_binary(arguments, "flush")?;
    run(&file.stream, ByteStream::flush)?;
    Ok(Py::None)
});

fn check_seekable(stream: &Shared, message: &str) -> PyResult<()> {
    if lock(stream).is_seekable() {
        Ok(())
    } else {
        Err(raise_unsupported(message))
    }
}

fn whence(arguments: &Args) -> PyResult<c_int> {
    arguments.optional(2).map_or(Ok(0), c_integer)
}

callback!(binary_seek, |arguments| {
    let file = open_binary(arguments, "seek")?;
    let offset = arguments.get(1)?.index()?;
    let whence = whence(arguments)?;
    if !(0..=2).contains(&whence) {
        return Err(value_error(&format!("whence value {whence} unsupported")));
    }
    check_seekable(&file.stream, "File or stream is not seekable.")?;
    run(&file.stream, |stream| stream.seek(offset, whence)).map(Py::Int)
});

callback!(binary_tell, |arguments| {
    let file = binary(arguments)?;
    if lock(&file.stream).closed {
        return Err(value_error("I/O operation on closed file"));
    }
    check_seekable(&file.stream, "File or stream is not seekable.")?;
    run(&file.stream, |stream| stream.tell()).map(Py::Int)
});

fn truncate(stream: &Shared, arguments: &Args) -> PyResult<Py> {
    let size = arguments.some(1).map(|value| value.index()).transpose()?;
    if !lock(stream).access.write {
        return Err(raise_unsupported("File not open for writing"));
    }
    run(stream, |stream| stream.truncate(size)).map(Py::Int)
}

callback!(binary_truncate, |arguments| {
    truncate(&open_binary(arguments, "truncate")?.stream, arguments)
});

callback!(binary_close, |arguments| {
    run(&binary(arguments)?.stream, ByteStream::close)?;
    Ok(Py::None)
});

callback!(binary_detach, |arguments| {
    let file = open_binary(arguments, "detach")?;
    run(&file.stream, ByteStream::flush)?;
    binary_raw_object(arguments.get(0)?, file).map(Obj::to_py)
});

callback!(binary_descriptor, |arguments| {
    let file = binary(arguments)?;
    let stream = lock(&file.stream);
    let (closed, descriptor) = (stream.closed, stream.fd);
    drop(stream);
    if closed {
        return Err(value_error("I/O operation on closed file"));
    }
    Ok(Py::Int(i64::from(descriptor)))
});

callback!(binary_is_terminal, |arguments| {
    let file = open_binary(arguments, "isatty")?;
    let descriptor = lock(&file.stream).fd;
    Ok(Py::Bool(is_terminal(descriptor)))
});

callback!(binary_readable, |arguments| {
    let file = open_binary(arguments, "readable")?;
    Ok(Py::Bool(lock(&file.stream).access.read))
});

callback!(binary_writable, |arguments| {
    let file = open_binary(arguments, "writable")?;
    Ok(Py::Bool(lock(&file.stream).access.write))
});

callback!(binary_seekable, |arguments| {
    let file = open_binary(arguments, "seekable")?;
    Ok(Py::Bool(lock(&file.stream).is_seekable()))
});

callback!(binary_enter, |arguments| {
    let file = binary(arguments)?;
    if lock(&file.stream).closed {
        return Err(value_error("I/O operation on closed file."));
    }
    Ok(arguments.get(0)?.to_py())
});

callback!(binary_closed, |arguments| {
    Ok(Py::Bool(lock(&binary(arguments)?.stream).closed))
});

callback!(binary_close_fd, |arguments| {
    Ok(Py::Bool(lock(&binary(arguments)?.stream).close_fd))
});

fn binary_raw_object(object: Obj, file: &BinaryFile) -> PyResult<Obj> {
    if let Some(raw) = object.dict_attribute(c"_kipferl_raw") {
        return Ok(raw);
    }
    let name = object.lookup(c"name")?;
    let raw = new_object(
        types()?.raw,
        BinaryFile {
            stream: file.stream.clone(),
            raw: true,
        },
    );
    object.set_dict(c"_kipferl_raw", &raw.to_py())?;
    if let Some(name) = name {
        raw.set_dict(c"name", &name.to_py())?;
    }
    if let Some(mode) = object.dict_attribute(c"mode") {
        raw.set_dict(c"mode", &mode.to_py())?;
    }
    Ok(raw)
}

callback!(binary_raw, |arguments| {
    let file = binary(arguments)?;
    if file.raw {
        return Err(raise_named(
            c"AttributeError",
            &[Py::from("'FileIO' object has no attribute 'raw'")],
        ));
    }
    binary_raw_object(arguments.get(0)?, file).map(Obj::to_py)
});

/// ` name='...'` for a repr, or nothing when the file has no name.
fn shown_field(object: Obj, name: &CStr, label: &str) -> PyResult<Vec<u8>> {
    let Some(value) = object.lookup(name)? else {
        return Ok(Vec::new());
    };
    let mut output = format!(" {label}=").into_bytes();
    output.extend(value.repr()?.str_bytes().unwrap_or_default());
    Ok(output)
}

callback!(binary_repr, |arguments| {
    let object = arguments.get(0)?;
    let file = binary(arguments)?;
    let mut output = format!("<_io.{}", object.type_name()).into_bytes();
    if file.raw && lock(&file.stream).closed {
        output.extend_from_slice(b" [closed]");
    } else {
        output.extend(shown_field(object, c"name", "name")?);
        if file.raw {
            output.extend(shown_field(object, c"mode", "mode")?);
            let close_fd = lock(&file.stream).close_fd;
            output.extend_from_slice(if close_fd {
                b" closefd=True"
            } else {
                b" closefd=False"
            });
        }
    }
    output.push(b'>');
    Ok(Py::Str(output))
});

// ---------------------------------------------------------------------------
// Shared by binary and text files
// ---------------------------------------------------------------------------

callback!(pub exit, |arguments| {
    arguments.get(0)?.call_method(c"close", &[])?;
    Ok(Py::None)
});

callback!(read_lines, |arguments| {
    let file = arguments.get(0)?;
    let hint = arguments
        .some(1)
        .map(|value| value.index())
        .transpose()?
        .and_then(|hint| usize::try_from(hint).ok())
        .filter(|hint| *hint > 0);
    let is_text = is_text(file);
    let mut lines = Vec::new();
    let mut total = 0_usize;
    loop {
        let line = if is_text {
            let state = readable_text(arguments)?;
            run_text(file, state, |stream, text| text.read_line(stream, None))?
        } else {
            let file = for_reading(arguments, "readline")?;
            run(&file.stream, |stream| stream.read_line(None))?
        };
        if line.is_empty() {
            break;
        }
        total = total.saturating_add(if is_text {
            super::codec::character_count(&line)
        } else {
            line.len()
        });
        lines.push(if is_text {
            Py::Str(line)
        } else {
            Py::Bytes(line)
        });
        if hint.is_some_and(|hint| total > hint) {
            break;
        }
    }
    Ok(Py::List(lines))
});

callback!(pub write_lines, |arguments| {
    let file = arguments.get(0)?;
    if is_text(file) {
        open_text(arguments)?;
    } else if is_binary(file) {
        open_binary(arguments, "write")?;
    } else if file.attribute(c"closed")?.truthy()? {
        return Err(value_error("I/O operation on closed file."));
    }
    arguments.get(1)?.for_each(|line| {
        file.call_method(c"write", &[line.to_py()])?;
        Ok(())
    })?;
    Ok(Py::None)
});

// ---------------------------------------------------------------------------
// Text files
// ---------------------------------------------------------------------------

fn readable_text(arguments: &Args) -> PyResult<&'static TextFile> {
    let state = open_text(arguments)?;
    if lock(&state.stream).access.read {
        Ok(state)
    } else {
        Err(raise_unsupported("not readable"))
    }
}

callback!(text_read, |arguments| {
    let state = readable_text(arguments)?;
    let limit = limit(arguments, 1)?;
    run_text(arguments.get(0)?, state, |stream, text| {
        text.read(stream, limit)
    })
    .map(Py::Str)
});

callback!(text_read_line, |arguments| {
    let state = readable_text(arguments)?;
    let limit = limit(arguments, 1)?;
    run_text(arguments.get(0)?, state, |stream, text| {
        text.read_line(stream, limit)
    })
    .map(Py::Str)
});

callback!(text_next, |arguments| {
    let state = readable_text(arguments)?;
    let line = run_text(arguments.get(0)?, state, |stream, text| {
        text.iterating = true;
        text.read_line(stream, None)
    })?;
    if line.is_empty() {
        guard(&state.text).iterating = false;
        return Err(raise_named(c"StopIteration", &[]));
    }
    Ok(Py::Str(line))
});

/// Write text and report nothing about its length.
fn write_text(file: Obj, text: &[u8]) -> PyResult<()> {
    let state = text_state(file)?;
    if is_closed(file, state)? {
        return Err(value_error("I/O operation on closed file."));
    }
    let external = {
        let stream = lock(&state.stream);
        if !stream.access.write {
            drop(stream);
            return Err(raise_unsupported("not writable"));
        }
        stream.target == Target::Object
    };
    let data = run_text(file, state, |_, state| state.encode(text))?;
    let flush = guard(&state.text).must_flush(text);
    if external {
        let target = Kept::new(source_object(file)?);
        target.get().call_method(c"write", &[Py::Bytes(data)])?;
        if flush {
            target.get().call_method(c"flush", &[])?;
        }
        return Ok(());
    }
    run(&state.stream, |stream| stream.push(&data))?;
    run(&state.stream, |stream| {
        if flush {
            stream.flush()
        } else {
            stream.write_out()
        }
    })
}

callback!(text_write, |arguments| {
    let file = arguments.get(0)?;
    let value = arguments.get(1)?;
    let Some(text) = value.str_bytes() else {
        return Err(type_error(&format!(
            "write() argument must be str, not {}",
            value.type_name()
        )));
    };
    write_text(file, &text)?;
    Ok(size(super::codec::character_count(&text)))
});

fn flush_text(file: Obj, state: &TextFile) -> PyResult<()> {
    if lock(&state.stream).target == Target::Object {
        source_object(file)?.call_method(c"flush", &[])?;
        return Ok(());
    }
    run(&state.stream, ByteStream::flush)
}

callback!(text_flush, |arguments| {
    flush_text(arguments.get(0)?, open_text(arguments)?)?;
    Ok(Py::None)
});

callback!(text_seek, |arguments| {
    let state = open_text(arguments)?;
    let file = arguments.get(0)?;
    let cookie = arguments.get(1)?.index()?;
    let whence = whence(arguments)?;
    if lock(&state.stream).target == Target::Object {
        flush_text(file, state)?;
        let position = source_object(file)?
            .call_method(c"seek", &[Py::Int(cookie), Py::Int(i64::from(whence))])?;
        lock(&state.stream).replace_unread(Vec::new());
        guard(&state.text).restart(cookie == 0 && whence == 0);
        return Ok(position.to_py());
    }
    check_seekable(&state.stream, "underlying stream is not seekable")?;
    match whence {
        0 if cookie < 0 => {
            return Err(value_error(&format!("negative seek position {cookie}")));
        }
        1 if cookie != 0 => {
            return Err(raise_unsupported("can't do nonzero cur-relative seeks"));
        }
        2 if cookie != 0 => {
            return Err(raise_unsupported("can't do nonzero end-relative seeks"));
        }
        0..=2 => {}
        other => {
            return Err(value_error(&format!(
                "invalid whence ({other}, should be 0, 1 or 2)"
            )));
        }
    }
    let transcoded = guard(&state.text).transcoded;
    if transcoded && cookie != 0 {
        return Err(raise_unsupported(
            "Kipferl can seek in UTF-16 and UTF-32 text only to the start or end",
        ));
    }
    let position = run(&state.stream, |stream| stream.seek(cookie, whence))?;
    let mut text = guard(&state.text);
    text.restart(position == 0);
    text.transcoded = false;
    drop(text);
    Ok(Py::Int(position))
});

callback!(text_tell, |arguments| {
    let state = open_text(arguments)?;
    if lock(&state.stream).target == Target::Object {
        let unread = i64::try_from(lock(&state.stream).unread().len()).unwrap_or(0);
        let position = source_object(arguments.get(0)?)?.call_method(c"tell", &[])?;
        return Ok(Py::Int(position.index()?.saturating_sub(unread)));
    }
    check_seekable(&state.stream, "underlying stream is not seekable")?;
    let (iterating, transcoded) = {
        let text = guard(&state.text);
        (text.iterating, text.transcoded)
    };
    if iterating {
        return Err(raise_named(
            c"OSError",
            &[Py::from("telling position disabled by next() call")],
        ));
    }
    if transcoded {
        return Err(raise_unsupported(
            "Kipferl cannot tell the position in UTF-16 and UTF-32 text",
        ));
    }
    run(&state.stream, |stream| stream.tell()).map(Py::Int)
});

callback!(text_truncate, |arguments| {
    let state = open_text(arguments)?;
    let file = arguments.get(0)?;
    if lock(&state.stream).target == Target::Object {
        flush_text(file, state)?;
        let size = arguments.optional(1).map_or(Py::None, Obj::to_py);
        return source_object(file)?
            .call_method(c"truncate", &[size])
            .map(Obj::to_py);
    }
    truncate(&state.stream, arguments)
});

callback!(text_close, |arguments| {
    let file = arguments.get(0)?;
    let state = text(arguments)?;
    if lock(&state.stream).target == Target::Object {
        if !is_closed(file, state)? {
            let target = Kept::new(source_object(file)?);
            target.get().call_method(c"flush", &[])?;
            target.get().call_method(c"close", &[])?;
        }
        lock(&state.stream).detach();
        return Ok(Py::None);
    }
    run(&state.stream, ByteStream::close)?;
    Ok(Py::None)
});

callback!(text_detach, |arguments| {
    let file = arguments.get(0)?;
    let state = text(arguments)?;
    flush_text(file, state)?;
    let buffer = buffer_object(file, state)?;
    *guard(&state.detached) = true;
    Ok(buffer.to_py())
});

fn buffer_object(file: Obj, state: &TextFile) -> PyResult<Obj> {
    if let Some(buffer) = file.dict_attribute(c"_kipferl_buffer") {
        return Ok(buffer);
    }
    let access = lock(&state.stream).access;
    let buffer = buffered_object(&state.stream, access)?;
    file.set_dict(c"_kipferl_buffer", &buffer.to_py())?;
    if let Some(name) = file.dict_attribute(c"name") {
        buffer.set_dict(c"name", &name.to_py())?;
    }
    let mode = match (access.read, access.write) {
        (true, true) => "rb+",
        (false, _) if access.append => "ab",
        (false, _) => "wb",
        _ => "rb",
    };
    buffer.set_dict(c"mode", &Py::from(mode))?;
    Ok(buffer)
}

callback!(text_buffer, |arguments| {
    buffer_object(arguments.get(0)?, text(arguments)?).map(Obj::to_py)
});

/// Ask the stream, or the Python object that stands in for it.
fn ask(arguments: &Args, name: &CStr, answer: impl Fn(&ByteStream) -> Py) -> PyResult<Py> {
    let state = open_text(arguments)?;
    if lock(&state.stream).target == Target::Object {
        return source_object(arguments.get(0)?)?
            .call_method(name, &[])
            .map(Obj::to_py);
    }
    Ok(answer(&lock(&state.stream)))
}

callback!(text_descriptor, |arguments| ask(
    arguments,
    c"fileno",
    |stream| Py::Int(i64::from(stream.fd))
));
callback!(text_is_terminal, |arguments| ask(
    arguments,
    c"isatty",
    |stream| Py::Bool(is_terminal(stream.fd))
));
callback!(text_readable, |arguments| ask(
    arguments,
    c"readable",
    |stream| Py::Bool(stream.access.read)
));
callback!(text_writable, |arguments| ask(
    arguments,
    c"writable",
    |stream| Py::Bool(stream.access.write)
));
callback!(text_seekable, |arguments| ask(
    arguments,
    c"seekable",
    |stream| Py::Bool(stream.is_seekable())
));

callback!(text_enter, |arguments| {
    open_text(arguments)?;
    Ok(arguments.get(0)?.to_py())
});

callback!(text_closed, |arguments| {
    let state = text(arguments)?;
    is_closed(arguments.get(0)?, state).map(Py::Bool)
});

callback!(text_encoding, |arguments| {
    let name = guard(&text(arguments)?.encoding_name).clone();
    Ok(Py::from(name))
});

callback!(text_errors, |arguments| {
    let name = guard(&text(arguments)?.errors_name).clone();
    Ok(Py::from(name))
});

callback!(text_line_buffering, |arguments| {
    let value = guard(&text(arguments)?.text).line_buffering;
    Ok(Py::Bool(value))
});

callback!(text_write_through, |arguments| {
    let value = guard(&text(arguments)?.text).write_through;
    Ok(Py::Bool(value))
});

callback!(text_newlines, |arguments| {
    let seen = guard(&text(arguments)?.text).seen;
    let mut found: Vec<Py> = [
        (seen.carriage_return, "\r"),
        (seen.line_feed, "\n"),
        (seen.both, "\r\n"),
    ]
    .into_iter()
    .filter(|(present, _)| *present)
    .map(|(_, end)| Py::from(end))
    .collect();
    Ok(match found.len() {
        0 => Py::None,
        1 => found.pop().unwrap_or(Py::None),
        _ => Py::Tuple(found),
    })
});

callback!(text_reconfigure, |arguments| {
    let state = open_text(arguments)?;
    let (encoding, errors) = (arguments.some(1), arguments.some(2));
    let newline = arguments
        .optional(3)
        .filter(|value| value.value().integer().is_none());
    flush_text(arguments.get(0)?, state)?;
    let previous = guard(&state.encoding_name).clone();
    let previous_errors = guard(&state.errors_name).clone();
    let options = TextOptions::parse(
        encoding,
        errors,
        newline.filter(|value| !value.is_none()),
        Some(&previous),
    )?;
    let keep_errors = encoding.is_none() && errors.is_none();
    let line_buffering = arguments.some(4).map(|value| value.truthy()).transpose()?;
    let write_through = arguments.some(5).map(|value| value.truthy()).transpose()?;
    let mut text = guard(&state.text);
    text.encoding = options.encoding;
    if !keep_errors {
        text.errors = options.errors;
    }
    if newline.is_some() {
        text.newline = options.newline;
    }
    if let Some(value) = line_buffering {
        text.line_buffering = value;
    }
    if let Some(value) = write_through {
        text.write_through = value;
    }
    drop(text);
    *guard(&state.encoding_name) = options.encoding_name;
    *guard(&state.errors_name) = if keep_errors {
        previous_errors
    } else {
        options.errors_name
    };
    Ok(Py::None)
});

callback!(text_repr, |arguments| {
    let object = arguments.get(0)?;
    let state = text(arguments)?;
    let mut output = format!("<_io.{}", object.type_name()).into_bytes();
    output.extend(shown_field(object, c"name", "name")?);
    output.extend(shown_field(object, c"mode", "mode")?);
    let encoding = guard(&state.encoding_name).clone();
    output.extend_from_slice(format!(" encoding='{encoding}'>").as_bytes());
    Ok(Py::Str(output))
});

// ---------------------------------------------------------------------------
// Standard streams, print() and input()
// ---------------------------------------------------------------------------

/// Error handling of the standard streams: `CPython` tolerates undecodable
/// bytes when the locale is C or POSIX.
fn standard_errors() -> &'static str {
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(std::env::var_os)
        .find(|value| !value.is_empty());
    match locale.as_ref().and_then(|value| value.to_str()) {
        None | Some("C" | "POSIX" | "C.UTF-8" | "C.utf8" | "UTF-8") => "surrogateescape",
        Some(_) => "strict",
    }
}

fn is_open(descriptor: c_int) -> bool {
    // SAFETY: `fcntl` with F_GETFD only takes integers.
    unsafe { libc::fcntl(descriptor, libc::F_GETFD) >= 0 }
}

/// Create `sys.stdin`, `sys.stdout` and `sys.stderr`.
pub fn install_standard_streams(sys: Obj) -> PyResult<()> {
    console::configure();
    let unbuffered = std::env::var_os("PYTHONUNBUFFERED").is_some_and(|value| !value.is_empty());
    let access = |write: bool| Access {
        read: !write,
        write,
        append: false,
    };
    let streams = [
        (0, c"stdin", c"__stdin__", "<stdin>", Target::Descriptor),
        (
            1,
            c"stdout",
            c"__stdout__",
            "<stdout>",
            Target::StandardOutput,
        ),
        (2, c"stderr", c"__stderr__", "<stderr>", Target::Descriptor),
    ];
    for (descriptor, attribute, original, name, target) in streams {
        if !is_open(descriptor) {
            sys.set_dict(attribute, &Py::None)?;
            sys.set_dict(original, &Py::None)?;
            continue;
        }
        let write = descriptor > 0;
        let stream = ByteStream::open(descriptor, target, access(write), BUFFER_SIZE);
        lock(&stream).close_fd = false;
        if descriptor == 0 {
            let _ = STANDARD_INPUT.set(stream.clone());
        }
        let errors_name = if descriptor == 2 {
            "backslashreplace"
        } else {
            standard_errors()
        };
        let options = TextOptions {
            encoding: Encoding::Utf8,
            encoding_name: "utf-8".to_owned(),
            errors: Errors::parse(errors_name).unwrap_or(Errors::Strict),
            errors_name: errors_name.to_owned(),
            newline: if write {
                Newline::LineFeed
            } else {
                Newline::Translate
            },
            line_buffering: descriptor == 2 || is_terminal(descriptor),
            write_through: write && (unbuffered || descriptor == 2),
        };
        let object = text_object(types()?.text, stream, options, false)?;
        sys.set_dict(attribute, &object.to_py())?;
        sys.set_dict(original, &object.to_py())?;
        object.set_dict(c"name", &Py::from(name))?;
        object.set_dict(c"mode", &Py::from(if write { "w" } else { "r" }))?;
    }
    set_console(console_print, console_flush, console_character);
    Ok(())
}

unsafe extern "C" fn console_print(text: *const c_char) {
    // SAFETY: the engine passes a NUL-terminated string.
    let text = unsafe { CStr::from_ptr(text) };
    let _ = console::write(text.to_bytes());
}

unsafe extern "C" fn console_flush() {
    let _ = console::flush();
}

/// One byte of standard input for the engine's debugger, or `EOF`.
unsafe extern "C" fn console_character() -> c_int {
    let Some(stream) = STANDARD_INPUT.get() else {
        return -1;
    };
    let mut stream = lock(stream);
    loop {
        if let Some(byte) = stream.unread().first() {
            let byte = c_int::from(*byte);
            stream.consume(1);
            return byte;
        }
        match stream.fill() {
            Ok(0) => return -1,
            Ok(_) | Err(Fail::Interrupted) => {}
            Err(_) => return -1,
        }
    }
}

fn standard_stream(name: &CStr) -> Option<Obj> {
    module(c"sys")
        .and_then(|sys| sys.dict_attribute(name))
        .filter(|stream| !stream.is_none())
}

/// Whether `write` and `flush` are the native ones.
fn is_plain_text(file: Obj) -> bool {
    TYPES
        .get()
        .is_some_and(|types| file.type_id() == types.text)
        && file.dict_attribute(c"write").is_none()
}

callback!(print, |arguments| {
    let separator = |index: usize, name: &str, default: &[u8]| -> PyResult<Vec<u8>> {
        arguments.some(index).map_or_else(
            || Ok(default.to_vec()),
            |value| {
                value.str_bytes().ok_or_else(|| {
                    type_error(&format!(
                        "{name} must be None or a string, not {}",
                        value.type_name()
                    ))
                })
            },
        )
    };
    let file = match arguments.some(3) {
        Some(file) => file,
        None => match standard_stream(c"stdout") {
            Some(file) => file,
            None => return Ok(Py::None),
        },
    };
    // `__str__` of a value may replace `sys.stdout`.
    let kept = Kept::new(file);
    let file = kept.get();
    let between = separator(1, "sep", b" ")?;
    let end = separator(2, "end", b"\n")?;
    let values = arguments.get(0)?.sequence().unwrap_or_default();
    if is_plain_text(file) {
        let mut output = Vec::new();
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                output.extend_from_slice(&between);
            }
            output.extend(value.str()?.str_bytes().unwrap_or_default());
        }
        output.extend_from_slice(&end);
        write_text(file, &output)?;
    } else {
        // Like CPython, pass every piece to the file on its own.
        let write = Kept::new(file.attribute(c"write")?);
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                write.get().call(&[Py::Str(between.clone())])?;
            }
            let text = value.str()?;
            write.get().call(&[text.to_py()])?;
        }
        write.get().call(&[Py::Str(end)])?;
    }
    if arguments.get(4)?.truthy()? {
        file.call_method(c"flush", &[])?;
    }
    Ok(Py::None)
});

callback!(input, |arguments| {
    if arguments.len() > 1 {
        return Err(type_error(&format!(
            "input expected at most 1 argument, got {}",
            arguments.len()
        )));
    }
    let lost = |name: &str| raise(Error::Runtime, &format!("input(): lost sys.{name}"));
    let source = Kept::new(standard_stream(c"stdin").ok_or_else(|| lost("stdin"))?);
    let output = Kept::new(standard_stream(c"stdout").ok_or_else(|| lost("stdout"))?);
    let (source, output) = (source.get(), output.get());
    if let Some(errors) = standard_stream(c"stderr") {
        errors.call_method(c"flush", &[])?;
    }
    if let Some(prompt) = arguments.optional(0) {
        let prompt = prompt.str()?;
        output.call_method(c"write", &[prompt.to_py()])?;
    }
    output.call_method(c"flush", &[])?;
    let line = source.call_method(c"readline", &[])?;
    let Some(mut line) = line.str_bytes() else {
        return Err(type_error("object.readline() returned non-string"));
    };
    if line.is_empty() {
        // CPython reads from a terminal through readline, whose error is empty.
        return Err(if is_terminal(0) && is_terminal(1) {
            raise_named(c"EOFError", &[])
        } else {
            raise(Error::Eof, "EOF when reading a line")
        });
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    Ok(Py::Str(line))
});

/// Runs when the process exits, however it does so.
extern "C" fn finish_streams() {
    let _ = console::flush();
    stream::flush_all();
    super::temporary::remove_all();
    if let Some(errno) = console::lost_output() {
        let error = match errno {
            0 => "OSError: could not write to standard output".to_owned(),
            libc::EPIPE => format!("BrokenPipeError: [Errno {errno}] {}", strerror(errno)),
            _ => format!("OSError: [Errno {errno}] {}", strerror(errno)),
        };
        let message = format!(
            "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' encoding='utf-8'>\n{error}\n"
        );
        let _ = write_descriptor(libc::STDERR_FILENO, message.as_bytes());
        // SAFETY: every stream is flushed, and CPython reports lost output
        // with this status.
        unsafe { libc::_exit(120) };
    }
}
