use std::ffi::{c_int, c_void};
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicI16, Ordering};

use kipferl_pocketpy_sys as ffi;

use super::bytes_methods::{DECODE, decode, encode_argument};
use super::py_api::{
    Args, Obj, Py, PyResult, callback, new_object, raise_named, type_error as wrong_type,
    value_error as failure,
};
use crate::native::{
    Arguments, RootFrame, Value, bind_type_method, bind_type_signature,
    create_type_with_destructor, return_string, return_value, type_error, type_object, value_error,
};

static BYTEARRAY_TYPE: AtomicI16 = AtomicI16::new(0);

#[repr(C)]
#[derive(Clone, Copy)]
struct ByteArrayState {
    data: *mut u8,
    length: usize,
}

impl ByteArrayState {
    const EMPTY: Self = Self {
        data: ptr::null_mut(),
        length: 0,
    };

    fn from_bytes(bytes: &[u8]) -> Self {
        if bytes.is_empty() {
            return Self::EMPTY;
        }
        let mut boxed = bytes.to_vec().into_boxed_slice();
        let state = Self {
            data: boxed.as_mut_ptr(),
            length: boxed.len(),
        };
        Box::leak(boxed);
        count_memory(size_of(state.length));
        state
    }

    const fn as_slice(&self) -> &[u8] {
        if self.length == 0 {
            return &[];
        }
        // SAFETY: non-empty states own exactly `length` initialized bytes until
        // PocketPy invokes `bytearray_destructor`.
        unsafe { slice::from_raw_parts(self.data, self.length) }
    }

    const fn as_mut_slice(&mut self) -> &mut [u8] {
        if self.length == 0 {
            return &mut [];
        }
        // SAFETY: non-empty states exclusively own exactly `length` writable
        // bytes until PocketPy invokes `bytearray_destructor`.
        unsafe { slice::from_raw_parts_mut(self.data, self.length) }
    }
}

/// Tell the garbage collector about memory that it cannot see.
fn count_memory(change: i64) {
    // SAFETY: this only changes a counter of the active VM.
    unsafe { ffi::py_addmemory(change) };
}

fn size_of(length: usize) -> i64 {
    i64::try_from(length).unwrap_or(i64::MAX)
}

unsafe extern "C" fn bytearray_destructor(userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    // SAFETY: every instance initializes its userdata as `ByteArrayState`.
    let state = unsafe { &mut *userdata.cast::<ByteArrayState>() };
    if state.length != 0 {
        let allocation = ptr::slice_from_raw_parts_mut(state.data, state.length);
        // SAFETY: `from_bytes` leaked this exact boxed slice and ownership is
        // transferred back exactly once by PocketPy's object destructor.
        unsafe { drop(Box::from_raw(allocation)) };
        count_memory(size_of(state.length).saturating_neg());
    }
    *state = ByteArrayState::EMPTY;
}

pub(super) fn is_bytearray(value: Value) -> bool {
    value.value_type() == BYTEARRAY_TYPE.load(Ordering::Acquire)
}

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
    bind_type_method(value_type, c"__bytes__", bytearray_bytes);
    bind_type_signature(value_type, DECODE, decode);
    builtins.set_attribute(c"bytearray", type_object(value_type));
}

/// Longer counts are refused before allocating: running out of memory would
/// end the program.
const MAX_COUNT: usize = 64 * 1024 * 1024;

fn state(value: Obj) -> Option<ByteArrayState> {
    is_bytearray(value.value()).then(|| {
        // SAFETY: the exact native type check establishes our userdata.
        unsafe { *value.value().userdata::<ByteArrayState>() }
    })
}

fn byte(item: Obj) -> PyResult<u8> {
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
    let encoded = arguments.some(2).is_some() || arguments.some(3).is_some();
    if source.is_str() {
        return if encoded {
            encode_argument(arguments, 1)
        } else {
            Err(wrong_type("string argument without an encoding"))
        };
    }
    if encoded {
        return Err(wrong_type("encoding without a string argument"));
    }
    if let Some(bytes) = source.bytes() {
        return Ok(bytes);
    }
    if let Some(state) = state(source) {
        return Ok(state.as_slice().to_vec());
    }
    if source.value().integer().is_some()
        || source.value().boolean().is_some()
        || source.lookup(c"__index__")?.is_some()
    {
        return zeros(source.index()?);
    }
    if let Some(convert) = source.lookup(c"tobytes")? {
        let converted = convert.call(&[])?;
        return converted
            .bytes()
            .ok_or_else(|| wrong_type("tobytes() returned non-bytes"));
    }
    if source.as_type().is_some() || source.lookup(c"__iter__")?.is_none() {
        return Err(wrong_type(&format!(
            "cannot convert '{}' object to bytearray",
            source.type_name()
        )));
    }
    let mut bytes = Vec::new();
    source.for_each(|item| {
        bytes.push(byte(item)?);
        Ok(())
    })?;
    Ok(bytes)
}

callback!(bytearray_new, |arguments| {
    let bytes = source_bytes(arguments)?;
    let value_type = BYTEARRAY_TYPE.load(Ordering::Acquire);
    Ok(new_object(value_type, ByteArrayState::from_bytes(&bytes)).to_py())
});

callback!(bytearray_bytes, |arguments| {
    let state = state(arguments.get(0)?).ok_or_else(|| wrong_type("expected bytearray"))?;
    Ok(Py::Bytes(state.as_slice().to_vec()))
});

unsafe extern "C" fn bytearray_len(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(instance) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    // SAFETY: method binding guarantees a bytearray receiver.
    let length = unsafe { (&*instance.userdata::<ByteArrayState>()).length };
    let Ok(length) = i64::try_from(length) else {
        return value_error(c"bytearray is too large");
    };
    let mut roots = RootFrame::new();
    let length = roots.integer(length);
    return_value(length)
}

fn number(key: Obj) -> PyResult<i64> {
    let is_number = key.value().integer().is_some()
        || key.value().boolean().is_some()
        || key.lookup(c"__index__")?.is_some();
    if is_number {
        return key.index();
    }
    Err(wrong_type(&format!(
        "bytearray indices must be integers or slices, not {}",
        key.type_name()
    )))
}

callback!(bytearray_getitem, |arguments| {
    let receiver = arguments.get(0)?;
    let key = arguments.get(1)?;
    if key.is(ffi::py_PredefinedType_tp_slice) {
        let bounds = SliceBounds::read(key)?;
        let state = state(receiver).ok_or_else(|| wrong_type("expected bytearray"))?;
        // CPython gives a bytearray. `struct`, `binascii`, `base64` and `gzip`
        // take only bytes here, so a slice stays bytes.
        return Ok(Py::Bytes(bounds.select(state.as_slice())));
    }
    let index = number(key)?;
    let state = state(receiver).ok_or_else(|| wrong_type("expected bytearray"))?;
    normalize_index(index, state.length)
        .and_then(|index| state.as_slice().get(index).copied())
        .map(|byte| Py::Int(i64::from(byte)))
        .ok_or_else(|| raise_named(c"IndexError", &[Py::from("bytearray index out of range")]))
});

callback!(bytearray_setitem, |arguments| {
    let receiver = arguments.get(0)?;
    let index = number(arguments.get(1)?)?;
    let value = byte(arguments.get(2)?)?;
    // `__index__` ran above, so nothing changes the state from here on.
    let mut state = state(receiver).ok_or_else(|| wrong_type("expected bytearray"))?;
    let slot = normalize_index(index, state.length)
        .and_then(|index| state.as_mut_slice().get_mut(index))
        .ok_or_else(|| raise_named(c"IndexError", &[Py::from("bytearray index out of range")]))?;
    *slot = value;
    Ok(Py::None)
});

fn normalize_index(index: i64, length: usize) -> Option<usize> {
    let length = i64::try_from(length).ok()?;
    let index = if index < 0 {
        index.checked_add(length)?
    } else {
        index
    };
    (0..length)
        .contains(&index)
        .then(|| usize::try_from(index).ok())
        .flatten()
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
            } else {
                value.index().map(Some)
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

    fn select(&self, bytes: &[u8]) -> Vec<u8> {
        let length = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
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
        let mut index = place(self.start, first);
        let stop = place(self.stop, last);
        let mut selected = Vec::new();
        while if self.step > 0 {
            index < stop
        } else {
            index > stop
        } {
            let byte = usize::try_from(index).ok().and_then(|at| bytes.get(at));
            selected.extend(byte);
            index = index.saturating_add(self.step);
        }
        selected
    }
}

unsafe extern "C" fn bytearray_repr(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(instance) = arguments.get(0) else {
        return type_error(c"missing native argument");
    };
    // SAFETY: method binding guarantees a bytearray receiver.
    let bytes = unsafe { (&*instance.userdata::<ByteArrayState>()).as_slice() };
    return_string(&repr(bytes))
}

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

unsafe extern "C" fn bytearray_eq(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(2, 2) {
        return false;
    }
    let Some(instance) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    let Some(other) = arguments.get(1) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    // SAFETY: method binding guarantees a bytearray receiver.
    let bytes = unsafe { (&*instance.userdata::<ByteArrayState>()).as_slice() };
    let equal = if other.value_type() == BYTEARRAY_TYPE.load(Ordering::Acquire) {
        // SAFETY: the exact native type check establishes our userdata.
        bytes == unsafe { (&*other.userdata::<ByteArrayState>()).as_slice() }
    } else if other.is_type(ffi::py_PredefinedType_tp_bytes) {
        other.bytes().is_some_and(|other| bytes == other)
    } else {
        false
    };
    let mut roots = RootFrame::new();
    let equal = roots.boolean(equal);
    return_value(equal)
}
