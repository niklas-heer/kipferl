use crate::native::{NativeModule, NativeModuleKind, Value};

use super::py_api;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"zipfile",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_module: Value) {
    if let Some(module) = py_api::module(c"zipfile") {
        py_api::run_source(module, c"zipfile", include_str!("python/zipfile.py"));
    }
}
