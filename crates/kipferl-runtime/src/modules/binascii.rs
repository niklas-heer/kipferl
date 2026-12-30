use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::bytearray::buffer;
use super::encoding_core::{self, HexDecodeError};
use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, NativeSignature, NativeTypeAlias,
    RootFrame, Value, return_bytes, return_value, type_error, value_error, value_error_message,
};

const FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        name: c"hexlify",
        callback: hexlify,
    },
    NativeFunction {
        name: c"unhexlify",
        callback: unhexlify,
    },
    NativeFunction {
        name: c"b2a_hex",
        callback: hexlify,
    },
    NativeFunction {
        name: c"a2b_hex",
        callback: unhexlify,
    },
    NativeFunction {
        name: c"b2a_base64",
        callback: b2a_base64,
    },
    NativeFunction {
        name: c"a2b_base64",
        callback: a2b_base64,
    },
];

const SIGNATURES: &[NativeSignature] = &[NativeSignature {
    signature: c"crc32(data, value=0)",
    callback: crc32,
}];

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

unsafe extern "C" fn hexlify(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some(input) = one_bytes_argument(argc, stack) else {
        return false;
    };
    return_bytes(&encoding_core::hex_encode(&input))
}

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

unsafe extern "C" fn b2a_base64(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some(input) = one_bytes_argument(argc, stack) else {
        return false;
    };
    let mut output = encoding_core::base64_encode(&input, false);
    output.push(b'\n');
    return_bytes(&output)
}

unsafe extern "C" fn a2b_base64(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some(input) = one_bytes_or_string_argument(argc, stack) else {
        return false;
    };
    if !input.is_ascii() && has_string_argument(argc, stack) {
        return value_error(c"string argument should contain only ASCII characters");
    }
    match encoding_core::base64_decode(&input, false) {
        Ok(output) => return_bytes(&output),
        Err(error) => value_error_message(&error.to_string()),
    }
}

/// Tell whether the first argument is a str, whose bytes must be ASCII.
fn has_string_argument(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    arguments.get(0).and_then(Value::string).is_some()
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
        super::py_api::type_error(&format!(
            "'{}' object cannot be interpreted as an integer",
            super::py_api::type_name(found)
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

fn one_bytes_argument(argc: c_int, stack: ffi::py_StackRef) -> Option<Vec<u8>> {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return None;
    }
    let Some(input) = arguments.get(0).and_then(buffer) else {
        type_error(c"a bytes-like object is required");
        return None;
    };
    Some(input)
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
