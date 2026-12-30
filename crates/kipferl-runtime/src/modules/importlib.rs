//! `importlib`: the engine reloads a module, and this file gives the function
//! the parameter name and the error of `CPython`.

use kipferl_pocketpy_sys as ffi;

use super::py_api::{self, bind, callback, type_error};
use crate::native::{NativeModule, NativeModuleKind};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"importlib",
    kind: NativeModuleKind::ImportAndExtend,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(|_| {
        if let Some(module) = py_api::module(c"importlib") {
            if let Some(function) = module.dict_attribute(c"reload") {
                let _ = module.set_dict(c"_reload", &function.to_py());
            }
            bind(module, c"reload(module)", reload);
        }
    }),
};

callback!(reload, |arguments| {
    let target = arguments.get(0)?;
    if !target.is(ffi::py_PredefinedType_tp_module) {
        return Err(type_error("reload() argument must be a module"));
    }
    let module = py_api::import(c"importlib")?;
    Ok(module.call_method(c"_reload", &[target.to_py()])?.to_py())
});
