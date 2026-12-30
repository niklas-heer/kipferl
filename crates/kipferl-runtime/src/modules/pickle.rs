//! `pickle`: the arguments of `CPython` over the engine's own format.

use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

// The engine has one format for all protocols, which only Kipferl reads. It
// holds no names of Python 2, no 8-bit text and no buffers outside the data, so
// `fix_imports`, `encoding`, `errors` and `buffers` have nothing to change.
#[cfg(not(kipferl_precompiled_stdlib))]
const COMPATIBILITY_SOURCE: &str = r#"
from operator import index as _index

HIGHEST_PROTOCOL = 5
DEFAULT_PROTOCOL = 4

_write = dumps
_read = loads


def dumps(obj, protocol=None, *, fix_imports=True, buffer_callback=None):
    protocol = DEFAULT_PROTOCOL if protocol is None else _index(protocol)
    if protocol < 0:
        protocol = HIGHEST_PROTOCOL
    elif protocol > HIGHEST_PROTOCOL:
        raise ValueError(f"pickle protocol must be <= {HIGHEST_PROTOCOL}")
    if buffer_callback is not None and protocol < 5:
        raise ValueError("buffer_callback needs protocol >= 5")
    return _write(obj)


def loads(data, /, *, fix_imports=True, encoding="ASCII", errors="strict", buffers=()):
    for name, value in (("encoding", encoding), ("errors", errors)):
        if not isinstance(value, str):
            kind = "None" if value is None else type(value).__name__
            raise TypeError(f"loads() argument '{name}' must be str, not {kind}")
    if buffers is not None:
        iter(buffers)
    return _read(data)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"pickle",
    kind: NativeModuleKind::Extend,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_inline_module!(
            module,
            "inline/pickle.rs#COMPATIBILITY_SOURCE",
            COMPATIBILITY_SOURCE
        ),
        "embedded pickle layer failed"
    );
}
