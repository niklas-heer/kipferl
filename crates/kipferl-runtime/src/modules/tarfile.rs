//! `tarfile`: `CPython`'s module in Python over the native `_deflate`.

use super::py_api;
use crate::native::{NativeModule, NativeModuleKind};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"tarfile",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(|_| {
        if let Some(module) = py_api::module(c"tarfile") {
            py_api::run_python_asset!(module, c"tarfile", "python/tarfile.py");
        }
    }),
};
