use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::codec;
use super::file_types::{parse_encoding, parse_errors};
use super::os_error::{raise_decode, raise_encode};
use super::py_api::{self, Args, Obj, Py, PyResult, callback};
use crate::native::{Arguments, Value, bind_type_signature, return_bytes, type_error, value_error};

const MAX_BYTES_SIZE: usize = 64 * 1024 * 1024;

pub(super) fn register() {
    let bytes_type = crate::native::predefined_type(ffi::py_PredefinedType_tp_bytes);
    bind_type_signature(bytes_type, c"__mul__(self, count)", multiply);
    bind_type_signature(bytes_type, c"__rmul__(self, count)", multiply);
    bind_type_signature(bytes_type, DECODE, decode);
    let str_type = crate::native::predefined_type(ffi::py_PredefinedType_tp_str);
    bind_type_signature(
        str_type,
        c"encode(self, encoding='utf-8', errors='strict')",
        encode,
    );
}

pub(super) const DECODE: &std::ffi::CStr = c"decode(self, encoding='utf-8', errors='strict')";

/// The encoding and the error handler in arguments `first` and `first + 1`.
fn codec_arguments(arguments: &Args, first: usize) -> PyResult<(codec::Encoding, codec::Errors)> {
    let name = |value: Obj, argument: &str| {
        value.string().ok_or_else(|| {
            py_api::type_error(&format!(
                "argument '{argument}' must be str, not {}",
                value.type_name()
            ))
        })
    };
    let encoding = match arguments.some(first) {
        None => codec::Encoding::Utf8,
        Some(value) => parse_encoding(&name(value, "encoding")?)?,
    };
    let errors = match arguments.some(first.saturating_add(1)) {
        None => codec::Errors::Strict,
        Some(value) => parse_errors(&name(value, "errors")?)?,
    };
    Ok((encoding, errors))
}

/// Encode the `str` in argument `index`; the codec names follow it.
pub(super) fn encode_argument(arguments: &Args, index: usize) -> PyResult<Vec<u8>> {
    let text = arguments.get(index)?;
    let Some(input) = text.str_bytes() else {
        return Err(py_api::type_error(&format!(
            "expected str, not {}",
            text.type_name()
        )));
    };
    let (encoding, errors) = codec_arguments(arguments, index.saturating_add(1))?;
    codec::encode(&input, encoding, errors, true).map_err(|error| raise_encode(&error, &input))
}

callback!(encode, |arguments| Ok(Py::Bytes(encode_argument(
    arguments, 0
)?)));

callback!(pub(super) decode, |arguments| {
    let input = arguments.get(0)?.bytes_like()?;
    let (encoding, errors) = codec_arguments(arguments, 1)?;
    match codec::decode(&input, encoding, errors) {
        Ok(text) => Ok(Py::Str(text)),
        Err(error) => Err(raise_decode(&error, input)),
    }
});

unsafe extern "C" fn multiply(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(2, 2) {
        return false;
    }
    let Some(bytes) = arguments.get(0).and_then(Value::bytes) else {
        return type_error(c"expected bytes");
    };
    let Some(count) = arguments
        .get(1)
        .and_then(|count| count.integer().or_else(|| count.boolean().map(i64::from)))
    else {
        return type_error(c"can't multiply sequence by non-int");
    };
    if count <= 0 || bytes.is_empty() {
        return return_bytes(&[]);
    }
    let Ok(count) = usize::try_from(count) else {
        return value_error(c"repeated bytes are too large");
    };
    let Some(length) = bytes.len().checked_mul(count) else {
        return value_error(c"repeated bytes are too large");
    };
    if length > MAX_BYTES_SIZE {
        return value_error(c"repeated bytes are too large");
    }
    return_bytes(&bytes.repeat(count))
}
