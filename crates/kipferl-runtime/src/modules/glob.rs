//! `glob`, adapted from `CPython`'s Python source.
use super::py_api::{module, run_python_asset};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"glob",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    if let Some(module) = module(c"glob") {
        run_python_asset!(module, c"glob.py", "python/glob.py");
    }
}
