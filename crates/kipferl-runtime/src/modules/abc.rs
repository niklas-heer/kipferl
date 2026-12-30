//! `abc`: the module is written in Python. Virtual subclasses need a say in
//! `isinstance()` and `issubclass()`, which this file replaces.

use std::cell::RefCell;
use std::collections::HashSet;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    self, Args, Obj, Py, PyResult, Raised, bind, callback, is_subclass, type_error,
};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"abc",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

thread_local! {
    /// Classes that can have virtual subclasses.
    static ABSTRACT: RefCell<HashSet<ffi::py_Type>> = RefCell::new(HashSet::new());
}

fn initialize(_: Value) {
    let (Some(module), Some(builtins)) = (py_api::module(c"abc"), py_api::module(c"builtins"))
    else {
        return;
    };
    for (kept, name) in [
        (c"_isinstance", c"isinstance"),
        (c"_issubclass", c"issubclass"),
    ] {
        if let Some(function) = builtins.dict_attribute(name) {
            let _ = module.set_dict(kept, &function.to_py());
        }
    }
    bind(module, c"_is_abstract_base(cls)", is_abstract_base);
    py_api::run_source(module, c"abc", include_str!("python/abc.py"));
    bind(builtins, c"isinstance(obj, class_or_tuple, /)", isinstance);
    bind(builtins, c"issubclass(cls, class_or_tuple, /)", issubclass);
}

callback!(is_abstract_base, |args| {
    let value_type = args.get(0)?.as_type();
    let value_type = value_type.ok_or_else(|| type_error("a class is required"))?;
    ABSTRACT.with_borrow_mut(|types| types.insert(value_type));
    Ok(Py::None)
});

/// The builtin type that a class replaces. Classes cannot extend `int`, `str`
/// and `tuple`, so members of `IntEnum` and named tuples hold a value instead.
fn stands_in_for(class: ffi::py_Type) -> PyResult<Option<ffi::py_Type>> {
    let held = py_api::type_object(class).lookup(c"_kipferl_base")?;
    Ok(held.and_then(|held| held.as_type()))
}

/// The verdict of [`check`] for a tuple of classes.
fn check_any(derived: ffi::py_Type, bases: &[Obj]) -> PyResult<Option<bool>> {
    let mut known = true;
    for base in bases {
        match check(derived, base)? {
            Some(true) => return Ok(Some(true)),
            Some(false) => {}
            None => known = false,
        }
    }
    Ok(known.then_some(false))
}

/// Whether `derived` counts as `base`, or nothing if only the original
/// function knows, as for unions and wrong arguments.
fn check(derived: ffi::py_Type, base: &Obj) -> PyResult<Option<bool>> {
    if let Some(bases) = base.sequence() {
        // SAFETY: the VM is active; a failed call leaves `RecursionError` pending.
        if !unsafe { ffi::py_enterrecursion(1, 0, c" in __instancecheck__".as_ptr()) } {
            return Err(Raised);
        }
        let verdict = check_any(derived, &bases);
        // SAFETY: this ends the call that was counted above.
        unsafe { ffi::py_leaverecursion(1, 0) };
        return verdict;
    }
    let Some(base_type) = base.as_type() else {
        return Ok(None);
    };
    if is_subclass(derived, base_type) {
        return Ok(Some(true));
    }
    if stands_in_for(derived)?.is_some_and(|held| is_subclass(held, base_type)) {
        return Ok(Some(true));
    }
    if !ABSTRACT.with_borrow(|types| types.contains(&base_type)) {
        return Ok(None);
    }
    let derived = py_api::type_object(derived).to_py();
    let module = py_api::import(c"abc")?;
    let verdict = module.call_method(c"_subclass_check", &[base.to_py(), derived])?;
    verdict.truthy().map(Some)
}

fn original(name: &std::ffi::CStr, args: &Args) -> PyResult<Py> {
    let module = py_api::import(c"abc")?;
    let result = module.call_method(name, &[args.get(0)?.to_py(), args.get(1)?.to_py()])?;
    Ok(result.to_py())
}

callback!(isinstance, |args| {
    let verdict = check(args.get(0)?.type_id(), &args.get(1)?)?;
    verdict.map_or_else(
        || original(c"_isinstance", args),
        |found| Ok(Py::Bool(found)),
    )
});

callback!(issubclass, |args| {
    let verdict = match args.get(0)?.as_type() {
        Some(derived) => check(derived, &args.get(1)?)?,
        None => None,
    };
    verdict.map_or_else(
        || original(c"_issubclass", args),
        |found| Ok(Py::Bool(found)),
    )
});
