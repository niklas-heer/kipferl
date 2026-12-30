//! `tempfile`, adapted from `CPython`'s Python source.
use super::os::random_bytes;
use super::py_api::{Py, bind, callback, module, run_source};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"tempfile",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    if let Some(module) = module(c"tempfile") {
        bind(module, c"_random_name()", random_name);
        run_source(module, c"tempfile.py", include_str!("python/tempfile.py"));
    }
}

// Eight characters that no other process can guess.
callback!(random_name, |_| {
    const CHARACTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let mut name = Vec::with_capacity(8);
    while name.len() < 8 {
        // Values past the end are dropped, so every character is as likely.
        name.extend(
            random_bytes(16)?
                .into_iter()
                .filter_map(|byte| CHARACTERS.get(usize::from(byte & 63))),
        );
    }
    name.truncate(8);
    Ok(Py::Str(name))
});
