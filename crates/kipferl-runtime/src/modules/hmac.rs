use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::bytearray::buffer;
use super::hash_core::{self, Algorithm};
use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, RootFrame, Value, execute_module,
    return_bytes, return_value, type_error, value_error,
};

const COMPATIBILITY_SOURCE: &str = r#"
import binascii


def _buffer(data):
    if isinstance(data, str):
        raise TypeError("Strings must be encoded before hashing")
    if not isinstance(data, (bytes, bytearray)):
        raise TypeError("object supporting the buffer API required")
    if isinstance(data, bytes):
        return data
    # bytes() and iter() of the engine do not take a bytearray.
    return bytes([data[index] for index in range(len(data))])


class HMAC:
    def __reduce__(self):
        raise TypeError("cannot pickle '_hashlib.HMAC' object")

    def __init__(self, key, msg=None, digestmod=""):
        if not isinstance(key, (bytes, bytearray)):
            raise TypeError(f"key: expected bytes or bytearray, but got '{type(key).__name__}'")
        if not digestmod:
            raise TypeError("Missing required argument 'digestmod'.")
        self._key = _buffer(key)
        self._message = b"" if msg is None else _buffer(msg)
        if isinstance(digestmod, str):
            self._algorithm = digestmod.lower().replace("-", "")
        else:
            self._algorithm = digestmod.__name__
        if self._algorithm not in ("md5", "sha1", "sha256", "sha512"):
            raise ValueError("unsupported hash type")
        self.digest_size = len(self.digest())
        self.block_size = 128 if self._algorithm == "sha512" else 64

    def update(self, msg):
        self._message += _buffer(msg)

    def digest(self):
        return _hmac_digest(self._algorithm, self._key, self._message)

    def hexdigest(self):
        return binascii.hexlify(self.digest()).decode()

    def copy(self):
        return HMAC(self._key, self._message, self._algorithm)


def new(key, msg=None, digestmod=""):
    return HMAC(key, msg, digestmod)
"#;

const FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        name: c"_hmac_digest",
        callback: hmac_digest,
    },
    NativeFunction {
        name: c"compare_digest",
        callback: compare_digest,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"hmac",
    kind: NativeModuleKind::Create,
    functions: FUNCTIONS,
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

#[expect(
    clippy::panic,
    reason = "Initialization runs before user code; failure to compile the checked-in compatibility source is a fatal runtime build defect."
)]
fn initialize(module: Value) {
    if !execute_module(module, COMPATIBILITY_SOURCE) {
        // SAFETY: initialization failed with a live PocketPy exception.
        unsafe { kipferl_pocketpy_sys::py_printexc() };
        panic!("embedded hmac compatibility layer failed");
    }
}

unsafe extern "C" fn hmac_digest(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(3, 3) {
        return false;
    }
    let Some(name) = arguments.get(0).and_then(Value::string) else {
        return type_error(c"hash name must be a string");
    };
    let Some(key) = arguments.get(1).and_then(buffer) else {
        return type_error(c"key must be bytes");
    };
    let Some(message) = arguments.get(2).and_then(buffer) else {
        return type_error(c"msg must be bytes");
    };
    let Some(algorithm) = Algorithm::parse(&name) else {
        return value_error(c"unsupported hash type");
    };
    return_bytes(&hash_core::hmac(algorithm, &key, &message))
}

unsafe extern "C" fn compare_digest(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(2, 2) {
        return false;
    }
    let Some(left) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    let Some(right) = arguments.get(1) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    let (left, right) = if let (Some(left), Some(right)) = (buffer(left), buffer(right)) {
        (left, right)
    } else if let (Some(left), Some(right)) = (left.string(), right.string()) {
        if !left.is_ascii() || !right.is_ascii() {
            return type_error(c"comparing strings with non-ASCII characters is not supported");
        }
        (left.into_bytes(), right.into_bytes())
    } else {
        return type_error(c"unsupported operand types for compare_digest");
    };
    let mut difference = left.len() ^ right.len();
    for index in 0..left.len().max(right.len()) {
        let left_byte = left.get(index).copied().unwrap_or(0);
        let right_byte = right.get(index).copied().unwrap_or(0);
        difference |= usize::from(left_byte ^ right_byte);
    }
    let mut roots = RootFrame::new();
    let result = roots.boolean(difference == 0);
    return_value(result)
}
