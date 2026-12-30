use std::ffi::{c_int, c_void};

use kipferl_pocketpy_sys as ffi;

use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, RootFrame, Value, execute_module,
    return_value, runtime_error,
};

unsafe extern "C" {
    pub(super) fn getentropy(buffer: *mut c_void, length: usize) -> c_int;
}

const FUNCTIONS: &[NativeFunction] = &[NativeFunction {
    name: c"_kipferl_secure_word",
    callback: secure_word,
}];

const COMPATIBILITY_SOURCE: &str = r#"
_rust_original_random_choice = choice
_rust_original_random_seed = seed
_rust_original_random_randint = randint
_seeded = False


def seed(a=None):
    global _seeded
    _rust_original_random_seed(a)
    _seeded = a is not None


def _word():
    # A seeded program expects the same numbers in each run.
    if _seeded:
        return _rust_original_random_randint(0, 4611686018427387903)
    return _kipferl_secure_word()


def _check_integer(value):
    if not isinstance(value, int):
        raise TypeError(f"'{type(value).__name__}' object cannot be interpreted as an integer")


def randrange(start, stop=None, step=1):
    _check_integer(start)
    if stop is not None:
        _check_integer(stop)
    _check_integer(step)
    if stop is None:
        stop = start
        start = 0
    if step == 0:
        raise ValueError("zero step for randrange()")
    if step > 0:
        if start >= stop:
            raise ValueError("empty range for randrange()")
        count = (stop - start - 1) // step + 1
    else:
        if start <= stop:
            raise ValueError("empty range for randrange()")
        count = (start - stop - 1) // (-step) + 1
    return start + (_word() % count) * step


def choice(sequence):
    if isinstance(sequence, str):
        if len(sequence) == 0:
            raise IndexError("Cannot choose from an empty sequence")
        return sequence[randrange(len(sequence))]
    return _rust_original_random_choice(sequence)


def sample(population, count):
    if not isinstance(population, list):
        raise TypeError("population must be a list")
    if count < 0 or count > len(population):
        raise ValueError("sample larger than population or is negative")
    working = population.copy()
    result = []
    for _ in range(count):
        index = randrange(len(working))
        result.append(working.pop(index))
    return result


def getrandbits(count):
    if count < 0:
        raise ValueError("number of bits must be non-negative")
    if count == 0:
        return 0
    if count > 62:
        raise ValueError("k too large (max 62)")
    return _word() & ((1 << count) - 1)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"random",
    kind: NativeModuleKind::ImportAndExtend,
    functions: FUNCTIONS,
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_module(module, COMPATIBILITY_SOURCE),
        "embedded random compatibility layer failed"
    );
}

#[expect(
    clippy::expect_used,
    reason = "secure_bytes(8) returns exactly eight bytes; the high bits are masked so the result fits i64."
)]
unsafe extern "C" fn secure_word(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(0, 0) {
        return false;
    }

    let Some(bytes) = secure_bytes(8) else {
        return runtime_error(c"OS random source failed");
    };

    let value =
        u64::from_le_bytes(bytes.try_into().expect("requested eight bytes")) & ((1_u64 << 62) - 1);
    let mut roots = RootFrame::new();
    let value = roots.integer(value.cast_signed());
    return_value(value)
}

pub(super) fn secure_bytes(length: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0_u8; length];
    for chunk in bytes.chunks_mut(256) {
        // SAFETY: every chunk is a distinct writable region no larger than
        // getentropy's 256-byte request limit. All supported macOS and Linux
        // release targets provide the function.
        if unsafe { getentropy(chunk.as_mut_ptr().cast(), chunk.len()) } != 0 {
            return None;
        }
    }
    Some(bytes)
}
