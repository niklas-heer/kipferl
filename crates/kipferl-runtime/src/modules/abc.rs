//! `abc`: the module is written in Python. Virtual subclasses need a say in
//! `isinstance()` and `issubclass()`, which this file replaces.

use std::cell::RefCell;
use std::collections::HashSet;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    self, Args, Obj, Py, PyResult, Raised, bind, callback, is_subclass, type_error,
};
use crate::native::{NativeModule, NativeModuleKind, Value, predefined_type};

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
    /// Protocols that `typing.runtime_checkable` marked.
    static PROTOCOLS: RefCell<HashSet<ffi::py_Type>> = RefCell::new(HashSet::new());
}

/// Replace both functions before the program runs: `sys.version_info` stands
/// in for a tuple, also in a program that never imports `abc`.
pub fn register() {
    let Some(builtins) = py_api::module(c"builtins") else {
        return;
    };
    let originals = py_api::new_module(c"_abc");
    for name in [c"isinstance", c"issubclass"] {
        if let Some(function) = builtins.dict_attribute(name) {
            let _ = originals.set_dict(name, &function.to_py());
        }
    }
    bind(builtins, c"isinstance(obj, class_or_tuple, /)", isinstance);
    bind(builtins, c"issubclass(cls, class_or_tuple, /)", issubclass);
}

fn initialize(_: Value) {
    let Some(module) = py_api::module(c"abc") else {
        return;
    };
    bind(module, c"_is_abstract_base(cls)", is_abstract_base);
    bind(module, c"_is_runtime_protocol(cls)", is_runtime_protocol);
    py_api::run_python_asset!(module, c"abc", "python/abc.py");
}

fn class_argument(args: &Args) -> PyResult<ffi::py_Type> {
    let value_type = args.get(0)?.as_type();
    value_type.ok_or_else(|| type_error("a class is required"))
}

callback!(is_abstract_base, |args| {
    let value_type = class_argument(args)?;
    ABSTRACT.with_borrow_mut(|types| types.insert(value_type));
    Ok(Py::None)
});

callback!(is_runtime_protocol, |args| {
    let value_type = class_argument(args)?;
    PROTOCOLS.with_borrow_mut(|types| types.insert(value_type));
    Ok(Py::None)
});

/// The builtin type that a class replaces. Classes cannot extend `int`, `str`
/// and `tuple`, so members of `IntEnum` and named tuples hold a value instead.
fn stands_in_for(class: ffi::py_Type) -> PyResult<Option<ffi::py_Type>> {
    let held = py_api::type_object(class).lookup(c"_kipferl_base")?;
    Ok(held.and_then(|held| held.as_type()))
}

/// The verdict of [`check_class`] for a class or a tuple of them, which can
/// hold other tuples. `value` is empty for `issubclass()`.
fn check(derived: ffi::py_Type, value: Option<&Obj>, base: &Obj) -> PyResult<bool> {
    let mut levels = 0;
    let verdict = check_nested(derived, value, base, &mut levels);
    // SAFETY: this ends the calls that `check_nested` counted.
    unsafe { ffi::py_leaverecursion(levels, 0) };
    verdict
}

fn check_nested(
    derived: ffi::py_Type,
    value: Option<&Obj>,
    base: &Obj,
    levels: &mut std::ffi::c_int,
) -> PyResult<bool> {
    let decide = |base: &Obj| {
        let verdict = check_class(derived, value, base)?;
        verdict.map_or_else(|| original(derived, value, base), Ok)
    };
    let mut base = *base;
    if !base.is(ffi::py_PredefinedType_tp_tuple) {
        // A named tuple holds its tuple instead of being one.
        match base.dict_attribute(c"_kipferl_native") {
            Some(held) if base.as_type().is_none() && held.is(ffi::py_PredefinedType_tp_tuple) => {
                base = held;
            }
            _ => return decide(&base),
        }
    }
    let mut open: Vec<(Obj, usize)> = vec![(base, 0)];
    while let Some((bases, index)) = open.last_mut() {
        if *index == 0 {
            let place = if value.is_some() {
                c" in __instancecheck__"
            } else {
                c" in __subclasscheck__"
            };
            // SAFETY: the VM is active; a failed call leaves `RecursionError` pending.
            if !unsafe { ffi::py_enterrecursion(1, 0, place.as_ptr()) } {
                return Err(Raised);
            }
            *levels = levels.saturating_add(1);
        }
        let Some(base) = bases.item(*index) else {
            open.pop();
            // SAFETY: this ends the call that was counted for the tuple.
            unsafe { ffi::py_leaverecursion(1, 0) };
            *levels = levels.saturating_sub(1);
            continue;
        };
        *index = index.saturating_add(1);
        if base.is(ffi::py_PredefinedType_tp_tuple) {
            open.push((base, 0));
            continue;
        }
        if decide(&base)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `derived` counts as `base`, or nothing if only the original
/// function knows, as for unions and wrong arguments. `isinstance()` gives the
/// value too, because the attributes of an object count for a protocol.
fn check_class(derived: ffi::py_Type, value: Option<&Obj>, base: &Obj) -> PyResult<Option<bool>> {
    let Some(base_type) = base.as_type() else {
        return Ok(None);
    };
    if is_subclass(derived, base_type) {
        return Ok(Some(true));
    }
    if stands_in_for(derived)?.is_some_and(|held| is_subclass(held, base_type)) {
        return Ok(Some(true));
    }
    if PROTOCOLS.with_borrow(|types| types.contains(&base_type)) {
        let mut arguments = vec![base.to_py(), py_api::type_object(derived).to_py()];
        arguments.extend(value.map(|value| value.to_py()));
        let module = py_api::import(c"typing")?;
        let verdict = module.call_method(c"_protocol_check", &arguments)?;
        return verdict.truthy().map(Some);
    }
    if !ABSTRACT.with_borrow(|types| types.contains(&base_type)) {
        // The engine tells functions of its own from those of the program, and
        // `bool` does not derive from `int` in it.
        let is_special = [
            ffi::py_PredefinedType_tp_bool,
            ffi::py_PredefinedType_tp_function,
            ffi::py_PredefinedType_tp_nativefunc,
            ffi::py_PredefinedType_tp_boundmethod,
        ]
        .into_iter()
        .any(|kind| predefined_type(kind) == derived);
        return Ok((!is_special).then_some(false));
    }
    let derived = py_api::type_object(derived).to_py();
    let module = py_api::import(c"abc")?;
    let verdict = module.call_method(c"_subclass_check", &[base.to_py(), derived])?;
    verdict.truthy().map(Some)
}

/// Ask the function of the engine.
fn original(derived: ffi::py_Type, value: Option<&Obj>, base: &Obj) -> PyResult<bool> {
    let module = py_api::import(c"_abc")?;
    let (name, subject) = value.map_or_else(
        || (c"issubclass", py_api::type_object(derived)),
        |value| (c"isinstance", *value),
    );
    module
        .call_method(name, &[subject.to_py(), base.to_py()])?
        .truthy()
}

callback!(isinstance, |args| {
    let value = args.get(0)?;
    let classes = args.get(1)?;
    if check(value.type_id(), Some(&value), &classes)? {
        return Ok(Py::Bool(true));
    }
    // an object can say that it is of another class
    let claimed = value.lookup(c"__class__")?.and_then(|class| class.as_type());
    claimed
        .filter(|claimed| *claimed != value.type_id())
        .map_or(Ok(Py::Bool(false)), |claimed| {
            check(claimed, Some(&value), &classes).map(Py::Bool)
        })
});

callback!(issubclass, |args| {
    let derived = args
        .get(0)?
        .as_type()
        .ok_or_else(|| type_error("issubclass() arg 1 must be a class"))?;
    check(derived, None, &args.get(1)?).map(Py::Bool)
});
