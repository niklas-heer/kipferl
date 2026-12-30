use std::borrow::Cow;
use std::ffi::{CStr, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU16, Ordering};

use kipferl_pocketpy_sys as ffi;

use super::bytes_methods::{DECODE, decode, encode_argument};
use super::py_api::{
    Args, Obj, Py, PyResult, Raised, callback, method, new_object, raise_named,
    type_error as wrong_type, value_error as failure,
};
use super::text_methods::{self, arity, bytes_like, is_number};
use crate::native::{
    Callback, Value, bind_type_signature, create_type_with_destructor, type_object,
};

unsafe extern "C" {
    fn py_tpsetfinal(value_type: ffi::py_Type);
}

static BYTEARRAY_TYPE: AtomicU16 = AtomicU16::new(0);

/// The content is `data` without its first `start` bytes. Programs often take
/// a message from the front of a buffer, which then moves no data.
#[derive(Default)]
struct Content {
    data: Vec<u8>,
    start: usize,
}

impl Content {
    fn view(&self) -> &[u8] {
        self.data.get(self.start..).unwrap_or_default()
    }

    /// Put `new` in place of the bytes from `first` to `last`.
    fn splice(&mut self, first: usize, last: usize, new: &[u8]) {
        let removed = last.saturating_sub(first);
        if first == 0 && new.len() <= removed {
            self.start = self.start.saturating_add(removed.saturating_sub(new.len()));
            if let Some(place) = self
                .data
                .get_mut(self.start..self.start.saturating_add(new.len()))
            {
                place.copy_from_slice(new);
            }
            if self.start > self.data.len() >> 1 {
                self.data.drain(..self.start);
                self.start = 0;
            }
            return;
        }
        let (first, last) = (
            self.start.saturating_add(first),
            self.start.saturating_add(last),
        );
        self.data.splice(first..last, new.iter().copied());
    }
}

/// Tell the garbage collector about memory that it cannot see.
fn count_memory(before: usize, after: usize) {
    let size = |length: usize| i64::try_from(length).unwrap_or(i64::MAX);
    // SAFETY: this only changes a counter of the active VM.
    unsafe { ffi::py_addmemory(size(after).saturating_sub(size(before))) };
}

unsafe extern "C" fn bytearray_destructor(userdata: *mut c_void) {
    // SAFETY: `make` initializes the userdata of every instance as `Content`,
    // and the engine drops it once.
    let content = unsafe { ptr::read(userdata.cast::<Content>()) };
    count_memory(content.data.capacity(), 0);
}

pub(super) fn is_bytearray(value: Value) -> bool {
    value.value_type() == BYTEARRAY_TYPE.load(Ordering::Acquire)
}

const METHODS: &[(&CStr, Callback)] = &[
    (c"__bytes__", bytes),
    (c"__delitem__", delete),
    (c"__iadd__", extend_in_place),
    (c"__imul__", repeat_in_place),
    (c"append", append),
    (c"extend", extend),
    (c"insert", insert),
    (c"pop", pop),
    (c"remove", remove),
    (c"reverse", reverse),
    (c"clear", clear),
    (c"copy", copy),
];

pub(super) fn register() {
    // SAFETY: the builtins module is created by PocketPy initialization and
    // remains global for the VM lifetime.
    let builtins = unsafe { ffi::py_getmodule(c"builtins".as_ptr()) };
    assert!(!builtins.is_null(), "PocketPy builtins module is missing");
    // SAFETY: the non-null module reference is VM-global.
    let builtins = unsafe { Value::from_raw(builtins) };
    let value_type =
        create_type_with_destructor(builtins, c"bytearray", Some(bytearray_destructor));
    BYTEARRAY_TYPE.store(value_type, Ordering::Release);
    // `bytearray_new` makes no instances of a subclass, so nobody can have one.
    // SAFETY: the type was just registered.
    unsafe { py_tpsetfinal(value_type) };
    bind_type_signature(
        value_type,
        c"__new__(cls, source=b'', encoding=None, errors=None)",
        bytearray_new,
    );
    bind_type_signature(value_type, c"__len__(self)", bytearray_len);
    bind_type_signature(value_type, c"__getitem__(self, key)", bytearray_getitem);
    bind_type_signature(
        value_type,
        c"__setitem__(self, key, value)",
        bytearray_setitem,
    );
    bind_type_signature(value_type, c"__eq__(self, other)", bytearray_eq);
    bind_type_signature(value_type, c"__repr__(self)", bytearray_repr);
    bind_type_signature(value_type, DECODE, decode);
    for (name, callback) in METHODS {
        method(value_type, name, *callback);
    }
    text_methods::register(value_type);
    let slice = crate::native::predefined_type(ffi::py_PredefinedType_tp_slice);
    method(slice, c"indices", slice_indices);
    builtins.set_attribute(c"bytearray", type_object(value_type));
}

/// Longer counts are refused before allocating: running out of memory would
/// end the program.
const MAX_COUNT: usize = 64 * 1024 * 1024;

/// The content of a `bytearray`, until it changes.
pub(super) fn view(value: &Obj) -> Option<&[u8]> {
    is_bytearray(value.value()).then(|| {
        // SAFETY: the exact native type check establishes our userdata.
        unsafe { &*value.value().userdata::<Content>() }.view()
    })
}

/// A copy of the content of `bytes` or a `bytearray`.
pub(super) fn buffer(value: Value) -> Option<Vec<u8>> {
    if !is_bytearray(value) {
        return value.bytes();
    }
    // SAFETY: the exact native type check establishes our userdata.
    let content = unsafe { &*value.userdata::<Content>() };
    Some(content.view().to_vec())
}

fn receiver(value: &Obj) -> PyResult<&[u8]> {
    view(value).ok_or_else(|| wrong_type("expected bytearray"))
}

/// Change the content. `change` must run no Python code and borrow nothing
/// from this object.
fn edit<T>(arguments: &Args, change: impl FnOnce(&mut Content) -> PyResult<T>) -> PyResult<T> {
    let value = arguments.get(0)?;
    if !is_bytearray(value.value()) {
        return Err(wrong_type("expected bytearray"));
    }
    // SAFETY: the check above establishes our userdata, and nothing else
    // borrows it while `change` runs.
    let content = unsafe { &mut *value.value().userdata::<Content>() };
    let before = content.data.capacity();
    let result = change(content);
    count_memory(before, content.data.capacity());
    result
}

pub(super) fn make(data: Vec<u8>) -> Py {
    count_memory(0, data.capacity());
    let value_type = BYTEARRAY_TYPE.load(Ordering::Acquire);
    new_object(value_type, Content { data, start: 0 }).to_py()
}

pub(super) fn byte(item: Obj) -> PyResult<u8> {
    u8::try_from(item.index()?).map_err(|_| failure("byte must be in range(0, 256)"))
}

fn zeros(count: i64) -> PyResult<Vec<u8>> {
    if count < 0 {
        return Err(failure("negative count"));
    }
    let count = usize::try_from(count)
        .ok()
        .filter(|count| *count <= MAX_COUNT)
        .ok_or_else(|| failure("bytearray is too large (maximum 64 MiB)"))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(count)
        .map_err(|_| failure("unable to allocate bytearray"))?;
    bytes.resize(count, 0);
    Ok(bytes)
}

/// The content for `bytearray(source, encoding, errors)`.
fn source_bytes(arguments: &Args) -> PyResult<Vec<u8>> {
    let source = arguments.get(1)?;
    let encoded = arguments.some(2).is_some();
    if source.is_str() {
        return if encoded {
            encode_argument(arguments, 1, "bytearray")
        } else {
            Err(wrong_type("string argument without an encoding"))
        };
    }
    if encoded {
        return Err(wrong_type("encoding without a string argument"));
    }
    if arguments.some(3).is_some() {
        return Err(wrong_type("errors without a string argument"));
    }
    if is_number(&source)? {
        return zeros(source.index()?);
    }
    content(&source, || {
        format!(
            "cannot convert '{}' object to bytearray",
            source.type_name()
        )
    })
}

/// The bytes of a bytes-like object or an iterable of numbers.
fn content(source: &Obj, error: impl Fn() -> String) -> PyResult<Vec<u8>> {
    if source.is_bytes() || is_bytearray(source.value()) {
        return bytes_like(source).map(Cow::into_owned);
    }
    if let Some(convert) = source.lookup(c"tobytes")? {
        let converted = convert.call(&[])?;
        return converted
            .bytes()
            .ok_or_else(|| wrong_type("tobytes() returned non-bytes"));
    }
    if source.as_type().is_some() || source.lookup(c"__iter__")?.is_none() {
        return Err(wrong_type(&error()));
    }
    let mut bytes = Vec::new();
    source.for_each(|item| {
        bytes.push(byte(item)?);
        Ok(())
    })?;
    Ok(bytes)
}

callback!(bytearray_new, |arguments| source_bytes(arguments).map(make));

callback!(bytes, |arguments| {
    let value = arguments.get(0)?;
    Ok(Py::Bytes(receiver(&value)?.to_vec()))
});

callback!(copy, |arguments| {
    arity(arguments, "copy", 0, 0)?;
    let value = arguments.get(0)?;
    Ok(make(receiver(&value)?.to_vec()))
});

callback!(bytearray_len, |arguments| {
    let value = arguments.get(0)?;
    let length = receiver(&value)?.len();
    Ok(Py::Int(i64::try_from(length).unwrap_or(i64::MAX)))
});

fn index_error(message: &str) -> Raised {
    raise_named(c"IndexError", &[Py::from(message)])
}

fn number(key: Obj) -> PyResult<i64> {
    if is_number(&key)? {
        return key.index();
    }
    Err(wrong_type(&format!(
        "bytearray indices must be integers or slices, not {}",
        key.type_name()
    )))
}

callback!(bytearray_getitem, |arguments| {
    let value = arguments.get(0)?;
    let key = arguments.get(1)?;
    if key.is(ffi::py_PredefinedType_tp_slice) {
        let bounds = SliceBounds::read(key)?;
        let data = receiver(&value)?;
        let places = bounds.places(data.len());
        return Ok(make(
            places.filter_map(|at| data.get(at).copied()).collect(),
        ));
    }
    let index = number(key)?;
    let data = receiver(&value)?;
    normalize_index(index, data.len())
        .and_then(|index| data.get(index))
        .map(|byte| Py::Int(i64::from(*byte)))
        .ok_or_else(|| index_error("bytearray index out of range"))
});

callback!(bytearray_setitem, |arguments| {
    let key = arguments.get(1)?;
    let value = arguments.get(2)?;
    if key.is(ffi::py_PredefinedType_tp_slice) {
        if value.is_str() || is_number(&value)? || value.is(ffi::py_PredefinedType_tp_float) {
            return Err(wrong_type(
                "can assign only bytes, buffers, or iterables of ints in range(0, 256)",
            ));
        }
        let new = content(&value, || {
            format!("cannot convert '{}' object to bytearray", value.type_name())
        })?;
        return set_slice(arguments, key, &new);
    }
    let index = number(key)?;
    let value = byte(value)?;
    edit(arguments, |content| {
        let start = content.start;
        let place = normalize_index(index, content.view().len())
            .and_then(|index| content.data.get_mut(start.saturating_add(index)))
            .ok_or_else(|| index_error("bytearray index out of range"))?;
        *place = value;
        Ok(Py::None)
    })
});

callback!(delete, |arguments| {
    arity(arguments, "__delitem__", 1, 1)?;
    let key = arguments.get(1)?;
    if key.is(ffi::py_PredefinedType_tp_slice) {
        return set_slice(arguments, key, &[]);
    }
    let index = number(key)?;
    take(arguments, index, "bytearray index out of range").map(|_| Py::None)
});

/// Assign to a slice. Nothing in place of a slice deletes it.
fn set_slice(arguments: &Args, slice: Obj, new: &[u8]) -> PyResult<Py> {
    let bounds = SliceBounds::read(slice)?;
    edit(arguments, |content| {
        let length = content.view().len();
        if bounds.step == 1 {
            let (first, last) = bounds.range(length);
            content.splice(first, last.max(first), new);
            return Ok(Py::None);
        }
        let start = content.start;
        let mut places: Vec<usize> = bounds
            .places(length)
            .map(|at| start.saturating_add(at))
            .collect();
        if new.is_empty() {
            places.sort_unstable();
            let mut at = 0_usize;
            content.data.retain(|_| {
                let gone = places.binary_search(&at).is_ok();
                at = at.saturating_add(1);
                !gone
            });
            return Ok(Py::None);
        }
        if places.len() != new.len() {
            return Err(failure(&format!(
                "attempt to assign bytes of size {} to extended slice of size {}",
                new.len(),
                places.len()
            )));
        }
        for (at, byte) in places.iter().zip(new) {
            if let Some(place) = content.data.get_mut(*at) {
                *place = *byte;
            }
        }
        Ok(Py::None)
    })
}

/// Remove one byte and return it.
fn take(arguments: &Args, index: i64, error: &str) -> PyResult<u8> {
    edit(arguments, |content| {
        let index = normalize_index(index, content.view().len());
        let found = index.and_then(|index| Some((index, *content.view().get(index)?)));
        let (index, byte) = found.ok_or_else(|| index_error(error))?;
        content.splice(index, index.saturating_add(1), &[]);
        Ok(byte)
    })
}

callback!(pop, |arguments| {
    arity(arguments, "pop", 0, 1)?;
    let index = arguments
        .optional(1)
        .map_or(Ok(-1), |index| index.index())?;
    let value = arguments.get(0)?;
    if receiver(&value)?.is_empty() {
        return Err(index_error("pop from empty bytearray"));
    }
    take(arguments, index, "pop index out of range").map(|byte| Py::Int(i64::from(byte)))
});

callback!(append, |arguments| {
    arity(arguments, "append", 1, 1)?;
    let item = byte(arguments.get(1)?)?;
    edit(arguments, |content| {
        content.data.push(item);
        Ok(Py::None)
    })
});

callback!(insert, |arguments| {
    arity(arguments, "insert", 2, 2)?;
    let index = arguments.get(1)?.index()?;
    let item = byte(arguments.get(2)?)?;
    edit(arguments, |content| {
        let bounds = SliceBounds {
            start: Some(index),
            stop: None,
            step: 1,
        };
        let (at, _) = bounds.range(content.view().len());
        content.splice(at, at, &[item]);
        Ok(Py::None)
    })
});

callback!(remove, |arguments| {
    arity(arguments, "remove", 1, 1)?;
    let item = byte(arguments.get(1)?)?;
    let value = arguments.get(0)?;
    let found = receiver(&value)?.iter().position(|byte| *byte == item);
    let Some(index) = found.and_then(|index| i64::try_from(index).ok()) else {
        return Err(failure("value not found in bytearray"));
    };
    take(arguments, index, "").map(|_| Py::None)
});

callback!(reverse, |arguments| {
    arity(arguments, "reverse", 0, 0)?;
    edit(arguments, |content| {
        content
            .data
            .get_mut(content.start..)
            .unwrap_or_default()
            .reverse();
        Ok(Py::None)
    })
});

callback!(clear, |arguments| {
    arity(arguments, "clear", 0, 0)?;
    edit(arguments, |content| {
        *content = Content::default();
        Ok(Py::None)
    })
});

callback!(extend, |arguments| {
    arity(arguments, "extend", 1, 1)?;
    let source = arguments.get(1)?;
    let new = content(&source, || {
        format!("can't extend bytearray with {}", source.type_name())
    })?;
    edit(arguments, |content| {
        content.data.extend_from_slice(&new);
        Ok(Py::None)
    })
});

callback!(extend_in_place, |arguments| {
    let new = text_methods::operand(&arguments.get(1)?, "bytearray")?;
    edit(arguments, |content| {
        content.data.extend_from_slice(&new);
        Ok(())
    })?;
    arguments.get(0).map(Obj::to_py)
});

callback!(repeat_in_place, |arguments| {
    let value = arguments.get(0)?;
    let data = text_methods::repeated(receiver(&value)?, &arguments.get(1)?)?;
    edit(arguments, |content| {
        *content = Content { data, start: 0 };
        Ok(())
    })?;
    Ok(value.to_py())
});

fn normalize_index(index: i64, length: usize) -> Option<usize> {
    let length = i64::try_from(length).ok()?;
    let index = if index < 0 {
        index.checked_add(length)?
    } else {
        index
    };
    usize::try_from(index).ok().filter(|_| index < length)
}

struct SliceBounds {
    start: Option<i64>,
    stop: Option<i64>,
    step: i64,
}

impl SliceBounds {
    fn read(slice: Obj) -> PyResult<Self> {
        let bound = |name| -> PyResult<Option<i64>> {
            let value = slice.attribute(name)?;
            if value.is_none() {
                Ok(None)
            } else if is_number(&value)? {
                value.index().map(Some)
            } else {
                Err(wrong_type(
                    "slice indices must be integers or None or have an __index__ method",
                ))
            }
        };
        let step = bound(c"step")?.unwrap_or(1);
        if step == 0 {
            return Err(failure("slice step cannot be zero"));
        }
        Ok(Self {
            start: bound(c"start")?,
            stop: bound(c"stop")?,
            step,
        })
    }

    /// The first place and the one where the slice stops, both within reach.
    fn ends(&self, length: usize) -> (i64, i64) {
        let length = i64::try_from(length).unwrap_or(i64::MAX);
        let (lowest, highest) = if self.step > 0 {
            (0, length)
        } else {
            (-1, length.saturating_sub(1))
        };
        let place = |bound: Option<i64>, missing: i64| match bound {
            None => missing,
            Some(bound) if bound < 0 => bound.saturating_add(length).max(lowest),
            Some(bound) => bound.min(highest),
        };
        let (first, last) = if self.step > 0 {
            (lowest, highest)
        } else {
            (highest, lowest)
        };
        (place(self.start, first), place(self.stop, last))
    }

    /// The same for a step of one.
    fn range(&self, length: usize) -> (usize, usize) {
        let (first, last) = self.ends(length);
        let place = |bound| usize::try_from(bound).unwrap_or(0);
        (place(first), place(last))
    }

    fn places(&self, length: usize) -> impl Iterator<Item = usize> {
        let (first, end) = self.ends(length);
        let step = self.step;
        std::iter::successors(Some(first), move |at| at.checked_add(step))
            .take_while(move |at| if step > 0 { *at < end } else { *at > end })
            .filter_map(|at| usize::try_from(at).ok())
    }
}

callback!(slice_indices, |arguments| {
    arity(arguments, "indices", 1, 1)?;
    let length = usize::try_from(arguments.get(1)?.index()?)
        .map_err(|_| failure("length should not be negative"))?;
    let bounds = SliceBounds::read(arguments.get(0)?)?;
    let (start, stop) = bounds.ends(length);
    let places = [start, stop, bounds.step];
    Ok(Py::Tuple(places.into_iter().map(Py::Int).collect()))
});

callback!(bytearray_repr, |arguments| {
    let value = arguments.get(0)?;
    Ok(Py::from(repr(receiver(&value)?)))
});

/// `CPython` escapes the single quote here even between double quotes.
fn repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut text = String::from("bytearray(b");
    text.push(quote);
    for &byte in bytes {
        match byte {
            b'\'' => text.push_str("\\'"),
            b'\\' => text.push_str("\\\\"),
            b'\t' => text.push_str("\\t"),
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b' '..=b'~' => text.push(char::from(byte)),
            _ => {
                text.push_str("\\x");
                for digit in [byte >> 4, byte & 0xf] {
                    text.extend(char::from_digit(u32::from(digit), 16));
                }
            }
        }
    }
    text.push(quote);
    text.push(')');
    text
}

callback!(bytearray_eq, |arguments| {
    let (left, right) = (arguments.get(0)?, arguments.get(1)?);
    if !right.is_bytes() && !is_bytearray(right.value()) {
        return Ok(text_methods::not_implemented());
    }
    let equal = receiver(&left)? == &*bytes_like(&right)?;
    Ok(Py::Bool(equal))
});
