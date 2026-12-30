use crate::native::{NativeModule, NativeModuleKind, Value};

use super::py_api;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"gzip",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_module: Value) {
    if let Some(module) = py_api::module(c"gzip") {
        py_api::run_source(module, c"gzip", include_str!("python/gzip.py"));
    }
}
