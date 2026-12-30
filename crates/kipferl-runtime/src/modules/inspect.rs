//! `inspect`: the engine reads the parameters of a function, and this module
//! adds the signature objects of `CPython`, which are written in Python.

use super::py_api::{self, run_python_asset};
use crate::native::{NativeModule, NativeModuleKind};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"inspect",
    kind: NativeModuleKind::ImportAndExtend,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(|_| {
        if let Some(module) = py_api::module(c"inspect") {
            run_python_asset!(module, c"inspect", "python/inspect_signatures.py");
        }
    }),
};
