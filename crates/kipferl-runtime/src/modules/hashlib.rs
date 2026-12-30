use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::bytearray::buffer;
use super::hash_core::{self, Algorithm};
use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, Value, execute_module, return_bytes,
    type_error, value_error,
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


class _Hash:
    def __reduce__(self):
        raise TypeError("cannot pickle '_hashlib.HASH' object")

    def __init__(self, algorithm, data=b""):
        self._algorithm = algorithm
        self._data = _buffer(data)
        if algorithm == "md5":
            self.digest_size = 16
            self.block_size = 64
        elif algorithm == "sha1":
            self.digest_size = 20
            self.block_size = 64
        elif algorithm == "sha256":
            self.digest_size = 32
            self.block_size = 64
        else:
            self.digest_size = 64
            self.block_size = 128

    def update(self, data):
        self._data += _buffer(data)

    def digest(self):
        return _digest(self._algorithm, self._data)

    def hexdigest(self):
        return binascii.hexlify(self.digest()).decode()

    def copy(self):
        return _Hash(self._algorithm, self._data)


# No algorithm here is blocked for security, so `usedforsecurity` changes nothing,
# as in a CPython whose OpenSSL has no such policy.
def md5(string=b"", *, usedforsecurity=True):
    return _Hash("md5", string)


def sha1(string=b"", *, usedforsecurity=True):
    return _Hash("sha1", string)


def sha256(string=b"", *, usedforsecurity=True):
    return _Hash("sha256", string)


def sha512(string=b"", *, usedforsecurity=True):
    return _Hash("sha512", string)


def new(name, data=b"", *, usedforsecurity=True):
    normalized = name.lower().replace("-", "")
    if normalized not in ("md5", "sha1", "sha256", "sha512"):
        raise ValueError("unsupported hash type")
    return _Hash(normalized, data)


algorithms_guaranteed = {"md5", "sha1", "sha256", "sha512"}
algorithms_available = algorithms_guaranteed
"#;

const FUNCTIONS: &[NativeFunction] = &[NativeFunction {
    name: c"_digest",
    callback: digest,
}];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"hashlib",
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
        panic!("embedded hashlib compatibility layer failed");
    }
}

unsafe extern "C" fn digest(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(2, 2) {
        return false;
    }
    let Some(name) = arguments.get(0).and_then(Value::string) else {
        return type_error(c"hash name must be a string");
    };
    let Some(input) = arguments.get(1).and_then(buffer) else {
        return type_error(c"a bytes-like object is required");
    };
    let Some(algorithm) = Algorithm::parse(&name) else {
        return value_error(c"unsupported hash type");
    };
    return_bytes(&hash_core::digest(algorithm, &input))
}
