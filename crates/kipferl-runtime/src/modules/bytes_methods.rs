use kipferl_pocketpy_sys as ffi;

use super::codec;
use super::file_types::{parse_encoding, parse_errors};
use super::os_error::{raise_decode, raise_encode};
use super::py_api::{self, Args, Obj, Py, PyResult, callback};
use crate::native::bind_type_signature;

pub(super) fn register() {
    let bytes_type = crate::native::predefined_type(ffi::py_PredefinedType_tp_bytes);
    bind_type_signature(bytes_type, DECODE, decode);
    let str_type = crate::native::predefined_type(ffi::py_PredefinedType_tp_str);
    bind_type_signature(
        str_type,
        c"encode(self, encoding='utf-8', errors='strict')",
        encode,
    );
}

pub(super) const DECODE: &std::ffi::CStr = c"decode(self, encoding='utf-8', errors='strict')";

/// The encoding and the error handler in arguments `first` and `first + 1` of `function`.
fn codec_arguments(
    arguments: &Args,
    first: usize,
    function: &str,
) -> PyResult<(codec::Encoding, codec::Errors)> {
    let name = |value: Obj, argument: &str| {
        value.string().ok_or_else(|| {
            let found = if value.is_none() {
                String::from("None")
            } else {
                value.type_name()
            };
            py_api::type_error(&format!(
                "{function}() argument '{argument}' must be str, not {found}"
            ))
        })
    };
    let encoding = match arguments.optional(first) {
        None => codec::Encoding::Utf8,
        Some(value) => parse_encoding(&name(value, "encoding")?)?,
    };
    // `bytes()` and `bytearray()` pass their default on to the encoder: None
    let errors = arguments
        .optional(first.saturating_add(1))
        .filter(|value| function == "decode" || !value.is_none());
    let errors = match errors {
        None => codec::Errors::Strict,
        Some(value) => parse_errors(&name(value, "errors")?)?,
    };
    Ok((encoding, errors))
}

/// Encode the `str` in argument `index` of `function`; the codec names follow it.
pub(super) fn encode_argument(arguments: &Args, index: usize, function: &str) -> PyResult<Vec<u8>> {
    let text = arguments.get(index)?;
    let Some(input) = text.str_bytes() else {
        return Err(py_api::type_error(&format!(
            "expected str, not {}",
            text.type_name()
        )));
    };
    let (encoding, errors) = codec_arguments(arguments, index.saturating_add(1), function)?;
    codec::encode(&input, encoding, errors, true).map_err(|error| raise_encode(&error, &input))
}

callback!(encode, |arguments| Ok(Py::Bytes(encode_argument(
    arguments, 0, "encode"
)?)));

callback!(pub(super) decode, |arguments| {
    let input = arguments.get(0)?.bytes_like()?;
    let (encoding, errors) = codec_arguments(arguments, 1, "decode")?;
    match codec::decode(&input, encoding, errors) {
        Ok(text) => Ok(Py::Str(text)),
        Err(error) => Err(raise_decode(&error, input)),
    }
});
