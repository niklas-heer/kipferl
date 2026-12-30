use super::py_api;
use crate::native::{NativeModule, NativeModuleKind};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"configparser",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(|_| {
        if let Some(module) = py_api::module(c"configparser") {
            py_api::run_python_asset!(module, c"configparser", "python/configparser.py");
        }
    }),
};
