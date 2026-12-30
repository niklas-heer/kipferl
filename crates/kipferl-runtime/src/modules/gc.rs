//! `gc`: the engine's module, whose collector has one generation.

use std::ffi::c_int;

use super::py_api::{Py, callback, value_error};
use crate::native::{NativeModule, NativeModuleKind, NativeSignature};

unsafe extern "C" {
    fn py_gc_collect() -> c_int;
}

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"gc",
    kind: NativeModuleKind::Extend,
    functions: &[],
    signatures: &[NativeSignature {
        signature: c"collect(generation=2)",
        callback: collect,
    }],
    int_constants: &[],
    type_aliases: &[],
    initializer: None,
};

callback!(collect, |arguments| {
    // Every object is in the youngest generation, so each number collects all.
    if !(0..=2).contains(&arguments.get(0)?.index()?) {
        return Err(value_error("invalid generation"));
    }
    // SAFETY: a callback runs with an active VM, whose stack holds every value
    // that the caller still uses.
    Ok(Py::Int(i64::from(unsafe { py_gc_collect() })))
});
