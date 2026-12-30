//! `dataclasses`: the module is written in Python, and frozen classes refuse
//! assignments through the engine's attribute hooks.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{CStr, CString, c_char};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    self, Args, Obj, Py, PyResult, Raised, bind, callback, finish, raise_object, type_error,
};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"dataclasses",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

type GetHook = unsafe extern "C" fn(ffi::py_Ref, ffi::py_Name) -> bool;
type SetHook = unsafe extern "C" fn(ffi::py_Ref, ffi::py_Name, ffi::py_Ref) -> bool;

unsafe extern "C" {
    fn py_tphookattributes(
        value_type: ffi::py_Type,
        get: Option<GetHook>,
        set: Option<SetHook>,
        delete: Option<GetHook>,
        get_method: Option<GetHook>,
    );
    fn py_setattr(object: ffi::py_Ref, name: ffi::py_Name, value: ffi::py_Ref) -> bool;
    fn py_delattr(object: ffi::py_Ref, name: ffi::py_Name) -> bool;
    fn py_name2str(name: ffi::py_Name) -> *const c_char;
}

thread_local! {
    static FROZEN: RefCell<HashSet<ffi::py_Type>> = RefCell::new(HashSet::new());
}

fn initialize(_: Value) {
    let Some(module) = py_api::module(c"dataclasses") else {
        return;
    };
    bind(module, c"_freeze(cls)", freeze);
    let object = py_api::type_object(py_api::object_type());
    if object.dict_attribute(c"__setattr__").is_none() {
        // Programs initialize frozen instances with object.__setattr__().
        bind(object, c"__setattr__(*arguments)", set_attribute);
        bind(object, c"__delattr__(*arguments)", delete_attribute);
    }
    py_api::run_source(
        module,
        c"dataclasses",
        include_str!("python/dataclasses.py"),
    );
}

callback!(freeze, |args| {
    let class = args.get(0)?;
    let value_type = class
        .as_type()
        .ok_or_else(|| type_error("a class is required"))?;
    FROZEN.with_borrow_mut(|types| types.insert(value_type));
    set_hooks(value_type, Some(refuse_assignment), Some(refuse_deletion));
    Ok(Py::None)
});

fn set_hooks(value_type: ffi::py_Type, set: Option<SetHook>, delete: Option<GetHook>) {
    // SAFETY: the type is live and the hooks use the engine's ABI.
    unsafe { py_tphookattributes(value_type, None, set, delete, None) };
}

fn refuse(action: &str, name: ffi::py_Name) -> PyResult<Py> {
    // SAFETY: the engine passes an interned name with static storage.
    let name = unsafe { CStr::from_ptr(py_name2str(name)) }.to_string_lossy();
    let message = format!("cannot {action} field '{name}'");
    let module = py_api::module(c"dataclasses").ok_or_else(|| type_error(&message))?;
    let class = module.attribute(c"FrozenInstanceError")?;
    let error = class.call(&[message.as_str().into()])?;
    Err(raise_object(error))
}

unsafe extern "C" fn refuse_assignment(_: ffi::py_Ref, name: ffi::py_Name, _: ffi::py_Ref) -> bool {
    finish(refuse("assign to", name))
}

unsafe extern "C" fn refuse_deletion(_: ffi::py_Ref, name: ffi::py_Name) -> bool {
    finish(refuse("delete", name))
}

/// The object, the interned name and the value of an attribute call.
///
/// `object.__setattr__(x, name, value)` binds the class `object` as an extra
/// first argument; `x.__setattr__(name, value)` does not.
fn target(args: &Args, count: usize) -> PyResult<(Obj, ffi::py_Name, Option<Obj>)> {
    let arguments = args.get(0)?.sequence().unwrap_or_default();
    let start = arguments.len().checked_sub(count);
    let (object, name, value) = match start.and_then(|start| arguments.get(start..)) {
        Some([object, name]) => (*object, *name, None),
        Some([object, name, value]) => (*object, *name, Some(*value)),
        _ => {
            let expected = count.saturating_sub(1);
            return Err(type_error(&format!(
                "expected {expected} arguments, got {}",
                arguments.len().saturating_sub(1)
            )));
        }
    };
    let text = name
        .str_bytes()
        .and_then(|bytes| CString::new(bytes).ok())
        .ok_or_else(|| {
            type_error(&format!(
                "attribute name must be string, not '{}'",
                name.type_name()
            ))
        })?;
    // SAFETY: the text is NUL-terminated and the engine copies it.
    Ok((object, unsafe { ffi::py_name(text.as_ptr()) }, value))
}

/// Run `store` as if the object's class were not frozen.
fn without_hooks(object: &Obj, store: impl FnOnce() -> bool) -> PyResult<Py> {
    let value_type = object.type_id();
    let frozen = FROZEN.with_borrow(|types| types.contains(&value_type));
    if frozen {
        set_hooks(value_type, None, None);
    }
    let stored = store();
    if frozen {
        set_hooks(value_type, Some(refuse_assignment), Some(refuse_deletion));
    }
    if stored { Ok(Py::None) } else { Err(Raised) }
}

callback!(set_attribute, |args| {
    let (object, name, value) = target(args, 3)?;
    let value = value.ok_or(Raised)?;
    // SAFETY: the arguments are live and the name is interned.
    without_hooks(&object, || unsafe {
        py_setattr(object.raw(), name, value.raw())
    })
});

callback!(delete_attribute, |args| {
    let (object, name, _) = target(args, 2)?;
    // SAFETY: the arguments are live and the name is interned.
    without_hooks(&object, || unsafe { py_delattr(object.raw(), name) })
});
