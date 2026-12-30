//! `abc`: the module is written in Python. Virtual subclasses need a say in
//! `isinstance()` and `issubclass()`, which this file replaces.

use std::cell::{Cell, RefCell};

use kipferl_pocketpy_sys as ffi;

use super::file_types::method_like_function;
use super::py_api::{
    self, Args, Obj, Py, PyResult, Raised, bind, callback, is_subclass, object_type, type_error,
};
use super::reduce::find_name;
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

/// The marks of a class, for the types that have any.
const ABSTRACT: u8 = 1;
/// `typing.runtime_checkable` marked this protocol.
const PROTOCOL: u8 = 2;

thread_local! {
    /// The marks of each type, by its number.
    static MARKS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static NAMES: Cell<Option<Names>> = const { Cell::new(None) };
}

/// Names that most calls look for. The engine keeps each one at its place, and
/// asking for it by its text again takes longer than the lookup itself.
#[derive(Clone, Copy)]
struct Names {
    base: ffi::py_Name,
    class: ffi::py_Name,
    get: ffi::py_Name,
}

fn names() -> Names {
    NAMES.get().unwrap_or_else(|| {
        // SAFETY: the VM is active and the texts are NUL-terminated.
        let name = |text: &std::ffi::CStr| unsafe { ffi::py_name(text.as_ptr()) };
        Names {
            base: name(c"_kipferl_base"),
            class: name(c"__class__"),
            get: name(c"__getattribute__"),
        }
    })
}

fn mark(class: ffi::py_Type, mark: u8) {
    MARKS.with_borrow_mut(|marks| {
        let index = usize::from(class);
        if marks.len() <= index {
            marks.resize(index.saturating_add(1), 0);
        }
        if let Some(marks) = marks.get_mut(index) {
            *marks |= mark;
        }
    });
}

fn marks(class: ffi::py_Type) -> u8 {
    MARKS.with_borrow(|marks| marks.get(usize::from(class)).copied().unwrap_or(0))
}

/// Replace both functions before the program runs: `sys.version_info` stands
/// in for a tuple, also in a program that never imports `abc`.
pub fn register() {
    let Some(builtins) = py_api::module(c"builtins") else {
        return;
    };
    // A new VM has new names and types.
    NAMES.set(None);
    MARKS.with_borrow_mut(Vec::clear);
    NAMES.set(Some(names()));
    let originals = py_api::new_module(c"_abc");
    for name in [c"isinstance", c"issubclass"] {
        if let Some(function) = builtins.dict_attribute(name) {
            let _ = originals.set_dict(name, &function.to_py());
        }
    }
    // Without a signature, a call costs about half as much
    method_like_function(builtins, c"isinstance", isinstance);
    method_like_function(builtins, c"issubclass", issubclass);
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
    mark(class_argument(args)?, ABSTRACT);
    Ok(Py::None)
});

callback!(is_runtime_protocol, |args| {
    mark(class_argument(args)?, PROTOCOL);
    Ok(Py::None)
});

/// The builtin type that a class replaces. Classes cannot extend `int`, `str`
/// and `tuple`, so members of `IntEnum` and named tuples hold a value instead.
fn stands_in_for(class: ffi::py_Type) -> Option<ffi::py_Type> {
    find_name(class, names().base).and_then(|held| held.as_type())
}

/// The class that `value` names as its `__class__`, if that is another one.
/// A failed lookup of an attribute is slow, and a look at the class tells that
/// most values cannot name another one.
fn claimed_class(value: &Obj) -> PyResult<Option<ffi::py_Type>> {
    let class = value.type_id();
    let names = names();
    let get = |class| find_name(class, names.get);
    let is_usual = match (get(class), get(object_type())) {
        (Some(own), Some(usual)) => own.value().is_identical(usual.value()),
        (own, _) => own.is_none(),
    };
    if !is_builtin(class) && is_usual && find_name(class, names.class).is_none() {
        return Ok(None);
    }
    let claimed = value.lookup(c"__class__")?;
    let claimed = claimed.and_then(|claimed| claimed.as_type());
    Ok(claimed.filter(|claimed| *claimed != class))
}

/// Whether the engine itself has the type, and no Python code.
fn is_builtin(class: ffi::py_Type) -> bool {
    class <= predefined_type(ffi::py_PredefinedType_tp_KeyError)
}

/// The engine tells functions of its own from those of the program, and `bool`
/// does not derive from `int` in it. Only its own function knows the answer.
fn is_special(class: ffi::py_Type) -> bool {
    [
        ffi::py_PredefinedType_tp_bool,
        ffi::py_PredefinedType_tp_function,
        ffi::py_PredefinedType_tp_nativefunc,
        ffi::py_PredefinedType_tp_boundmethod,
    ]
    .into_iter()
    .any(|kind| predefined_type(kind) == class)
}

/// Plain data. No other type of the engine is safe to refuse at once: the
/// `__dict__` of an object says that it is a dict, for example.
fn is_data(class: ffi::py_Type) -> bool {
    [
        ffi::py_PredefinedType_tp_int,
        ffi::py_PredefinedType_tp_float,
        ffi::py_PredefinedType_tp_str,
        ffi::py_PredefinedType_tp_bytes,
        ffi::py_PredefinedType_tp_list,
        ffi::py_PredefinedType_tp_tuple,
        ffi::py_PredefinedType_tp_dict,
        ffi::py_PredefinedType_tp_NoneType,
    ]
    .into_iter()
    .any(|kind| predefined_type(kind) == class)
}

/// The verdict for the usual arguments, or nothing if it takes all rules.
fn quick_check(derived: ffi::py_Type, base: &Obj) -> Option<bool> {
    let decide = |base: &Obj| {
        let base = base.as_type()?;
        if is_builtin(derived) && is_special(derived) {
            return None;
        }
        let verdict = is_subclass(derived, base);
        (verdict || is_builtin(base) && is_data(derived)).then_some(verdict)
    };
    if !base.is(ffi::py_PredefinedType_tp_tuple) {
        return decide(base);
    }
    let mut index = 0_usize;
    while let Some(base) = base.item(index) {
        if decide(&base)? {
            return Some(true);
        }
        index = index.saturating_add(1);
    }
    Some(false)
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
    if base.as_type().is_some() {
        return decide(base);
    }
    let mut base = *base;
    if !base.is(ffi::py_PredefinedType_tp_tuple) {
        // A named tuple holds its tuple instead of being one.
        match base.dict_attribute(c"_kipferl_native") {
            Some(held) if held.is(ffi::py_PredefinedType_tp_tuple) => {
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
    if is_special(derived) && is_builtin(base_type) {
        return Ok(None);
    }
    if is_subclass(derived, base_type) {
        return Ok(Some(true));
    }
    if stands_in_for(derived).is_some_and(|held| is_subclass(held, base_type)) {
        return Ok(Some(true));
    }
    let marks = marks(base_type);
    if marks & PROTOCOL != 0 {
        let mut arguments = vec![base.to_py(), py_api::type_object(derived).to_py()];
        arguments.extend(value.map(|value| value.to_py()));
        let module = py_api::import(c"typing")?;
        let verdict = module.call_method(c"_protocol_check", &arguments)?;
        return verdict.truthy().map(Some);
    }
    if marks & ABSTRACT == 0 {
        return Ok(Some(false));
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

fn two(args: &Args, name: &str) -> PyResult<(Obj, Obj)> {
    match (args.optional(0), args.optional(1), args.len()) {
        (Some(subject), Some(classes), 2) => Ok((subject, classes)),
        (.., given) => Err(type_error(&format!(
            "{name} expected 2 arguments, got {given}"
        ))),
    }
}

callback!(isinstance, |args| {
    let (value, classes) = two(args, "isinstance")?;
    let class = value.type_id();
    if let Some(verdict) = quick_check(class, &classes) {
        return Ok(Py::Bool(verdict));
    }
    if check(class, Some(&value), &classes)? {
        return Ok(Py::Bool(true));
    }
    // an object can say that it is of another class
    claimed_class(&value)?.map_or(Ok(Py::Bool(false)), |claimed| {
        check(claimed, Some(&value), &classes).map(Py::Bool)
    })
});

callback!(issubclass, |args| {
    let (derived, classes) = two(args, "issubclass")?;
    let derived = derived
        .as_type()
        .ok_or_else(|| type_error("issubclass() arg 1 must be a class"))?;
    quick_check(derived, &classes)
        .map_or_else(|| check(derived, None, &classes), Ok)
        .map(Py::Bool)
});
