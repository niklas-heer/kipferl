use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::bytearray::buffer;
use super::encoding_core::{self, HexDecodeError};
use super::py_api::{self, Py, callback};
use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, NativeSignature, NativeTypeAlias,
    RootFrame, Value, return_bytes, return_value, type_error, value_error,
};

const FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        name: c"unhexlify",
        callback: unhexlify,
    },
    NativeFunction {
        name: c"a2b_hex",
        callback: unhexlify,
    },
];

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"crc32(data, value=0)",
        callback: crc32,
    },
    NativeSignature {
        signature: c"hexlify(data, sep=None, bytes_per_sep=1)",
        callback: hexlify,
    },
    NativeSignature {
        signature: c"b2a_hex(data, sep=None, bytes_per_sep=1)",
        callback: hexlify,
    },
    NativeSignature {
        signature: c"b2a_base64(data, /, *, newline=True)",
        callback: b2a_base64,
    },
    NativeSignature {
        signature: c"a2b_base64(data, /, *, strict_mode=False)",
        callback: a2b_base64,
    },
];

const TYPE_ALIASES: &[NativeTypeAlias] = &[
    NativeTypeAlias {
        name: c"Error",
        value_type: ffi::py_PredefinedType_tp_ValueError,
    },
    NativeTypeAlias {
        name: c"Incomplete",
        value_type: ffi::py_PredefinedType_tp_ValueError,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"binascii",
    kind: NativeModuleKind::Create,
    functions: FUNCTIONS,
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: TYPE_ALIASES,
    initializer: None,
};

callback!(hexlify, |arguments| {
    let data = arguments.get(0)?;
    let input = data.bytes_like()?;
    let group = arguments.get(2)?.index()?;
    let Some(separator) = arguments.some(1) else {
        return Ok(Py::Bytes(encoding_core::hex_encode(&input)));
    };
    // bytes.hex() places the separators. Only this function takes one that is
    // not ASCII, so it stands in for a colon until the end.
    let foreign = separator
        .string()
        .map(|text| text.chars().map(u32::from).collect())
        .or_else(|| {
            separator
                .bytes()
                .map(|data| data.into_iter().map(u32::from).collect())
        })
        .and_then(|codes: Vec<u32>| <[u32; 1]>::try_from(codes).ok())
        .and_then(|[code]| u8::try_from(code).ok())
        .filter(|code| !code.is_ascii());
    let shown = foreign.map_or_else(|| separator.to_py(), |_| Py::from(":"));
    let text = data.call_method(c"hex", &[shown, Py::Int(group)])?;
    let mut text = text.str_bytes().unwrap_or_default();
    if let Some(code) = foreign {
        for byte in text.iter_mut().filter(|byte| **byte == b':') {
            *byte = code;
        }
    }
    Ok(Py::Bytes(text))
});

callback!(b2a_base64, |arguments| {
    let input = arguments.get(0)?.bytes_like()?;
    let mut output = encoding_core::base64_encode(&input, false);
    if arguments.get(1)?.truthy()? {
        output.push(b'\n');
    }
    Ok(Py::Bytes(output))
});

callback!(a2b_base64, |arguments| {
    let data = arguments.get(0)?;
    let input = match data.str_bytes() {
        Some(text) if !text.is_ascii() => {
            return Err(py_api::value_error(
                "string argument should contain only ASCII characters",
            ));
        }
        Some(text) => text,
        None => data.bytes_like().map_err(|_| {
            py_api::type_error(&format!(
                "argument should be bytes, buffer or ASCII string, not '{}'",
                data.type_name()
            ))
        })?,
    };
    encoding_core::base64_decode(&input, arguments.get(1)?.truthy()?)
        .map(Py::Bytes)
        .map_err(|error| py_api::value_error(&error.to_string()))
});

unsafe extern "C" fn unhexlify(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some(input) = one_bytes_or_string_argument(argc, stack) else {
        return false;
    };
    match encoding_core::hex_decode(&input) {
        Ok(output) => return_bytes(&output),
        Err(HexDecodeError::OddLength) => value_error(c"Odd-length string"),
        Err(HexDecodeError::InvalidDigit) => value_error(c"Non-hexadecimal digit found"),
    }
}

unsafe extern "C" fn crc32(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(input) = arguments.get(0).and_then(buffer) else {
        return type_error(c"a bytes-like object is required");
    };
    // The declaration binder supplies the default second argument.
    let Some(value) = arguments.get(1).and_then(Value::integer) else {
        let found = arguments.get(1).map_or(0, Value::value_type);
        py_api::type_error(&format!(
            "'{}' object cannot be interpreted as an integer",
            py_api::type_name(found)
        ));
        return false;
    };
    let Ok(value) = u32::try_from(value & i64::from(u32::MAX)) else {
        return value_error(c"crc32() argument 2 is out of range");
    };
    let mut roots = RootFrame::new();
    let checksum = roots.integer(i64::from(encoding_core::crc32(&input, value)));
    return_value(checksum)
}

fn one_bytes_or_string_argument(argc: c_int, stack: ffi::py_StackRef) -> Option<Vec<u8>> {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return None;
    }
    let Some(value) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return None;
    };
    if let Some(bytes) = buffer(value) {
        return Some(bytes);
    }
    if let Some(string) = value.string() {
        return Some(string.into_bytes());
    }
    type_error(c"a bytes-like object is required");
    None
}
