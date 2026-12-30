//! `pathlib`, adapted from `CPython`'s Python source.
use super::py_api::{module, run_source};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"pathlib",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    if let Some(module) = module(c"pathlib") {
        run_source(module, c"pathlib.py", include_str!("python/pathlib.py"));
    }
}
