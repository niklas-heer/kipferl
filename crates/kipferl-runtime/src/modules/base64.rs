use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::bytearray::buffer;
use super::encoding_core;
use super::py_api::{Args, Py, PyResult, callback, type_error as raise_type_error};
use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, return_bytes, type_error,
    value_error, value_error_message,
};

const FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        name: c"b64decode",
        callback: b64decode,
    },
    NativeFunction {
        name: c"b64encode",
        callback: b64encode,
    },
    NativeFunction {
        name: c"urlsafe_b64encode",
        callback: urlsafe_b64encode,
    },
    NativeFunction {
        name: c"urlsafe_b64decode",
        callback: urlsafe_b64decode,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"base64",
    kind: NativeModuleKind::Extend,
    functions: FUNCTIONS,
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: None,
};

callback!(b64encode, |arguments| encode(arguments, false));
callback!(urlsafe_b64encode, |arguments| encode(arguments, true));

fn encode(arguments: &Args, urlsafe: bool) -> PyResult<Py> {
    if arguments.len() != 1 {
        let given = arguments.len();
        return Err(raise_type_error(&format!(
            "base64 encoding takes 1 argument, but {given} were given"
        )));
    }
    let input = arguments.get(0)?.bytes_like()?;
    Ok(Py::Bytes(encoding_core::base64_encode(&input, urlsafe)))
}

unsafe extern "C" fn b64decode(argc: c_int, stack: ffi::py_StackRef) -> bool {
    decode(argc, stack, false)
}

unsafe extern "C" fn urlsafe_b64decode(argc: c_int, stack: ffi::py_StackRef) -> bool {
    decode(argc, stack, true)
}

fn decode(argc: c_int, stack: ffi::py_StackRef, urlsafe: bool) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(value) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    let input = if let Some(bytes) = buffer(value) {
        bytes
    } else if let Some(string) = value.string() {
        if !string.is_ascii() {
            return value_error(c"string argument should contain only ASCII characters");
        }
        string.into_bytes()
    } else {
        return type_error(c"argument should be a bytes-like object or ASCII string");
    };
    match encoding_core::base64_decode(&input, urlsafe) {
        Ok(output) => return_bytes(&output),
        Err(error) => value_error_message(&error.to_string()),
    }
}
