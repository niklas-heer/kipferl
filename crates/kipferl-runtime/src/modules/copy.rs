use std::ffi::CStr;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    Kept, Obj, Py, PyResult, Raised, builtin, callback, module, new_type, raise_object, type_error,
    type_object,
};
use super::py_containers::{Roots, append, entries, insert, new_dict, new_list};
use super::reduce;
use crate::native::{NativeModule, NativeModuleKind, NativeSignature, Value, predefined_type};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"copy(x)",
        callback: copy,
    },
    NativeSignature {
        signature: c"deepcopy(x, memo=None)",
        callback: deepcopy,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"copy",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    let Some(module) = module(c"copy") else {
        return;
    };
    let base = predefined_type(ffi::py_PredefinedType_tp_Exception);
    let class = type_object(new_type(module, c"Error", base, None));
    // The old name of the class.
    let _ = module.set_dict(c"error", &class.to_py());
}

callback!(copy, |arguments| {
    let object = arguments.get(0)?;
    if is_shared(object) || is_exactly(object, &[c"tuple", c"frozenset", c"slice"]) {
        return Ok(object.to_py());
    }
    if object.is(ffi::py_PredefinedType_tp_list) {
        let result = Kept::build(&Py::List(Vec::new()))?;
        let mut index = 0;
        while let Some(item) = object.value().list_item(index) {
            result.get().value().list_append(item);
            index = index.saturating_add(1);
        }
        return Ok(result.get().to_py());
    }
    if object.is(ffi::py_PredefinedType_tp_dict) {
        let result = Kept::new(new_dict());
        for (key, value) in entries(&object)? {
            insert(&result.get(), &key, &value)?;
        }
        return Ok(result.get().to_py());
    }
    if object.is(ffi::py_PredefinedType_tp_namedict) || is_exactly(object, &[c"set", c"bytearray"])
    {
        // The names of an object are a dict in CPython.
        return object.call_method(c"copy", &[]).map(Obj::to_py);
    }
    if object.as_type().is_some() {
        return Ok(object.to_py());
    }
    if let Some(hook) = type_object(object.type_id()).lookup(c"__copy__")? {
        return hook.call(&[object.to_py()]).map(Obj::to_py);
    }
    let result = Kept::new(reduced(object, "shallow")?);
    reconstruct(object, result.get(), None).map(Obj::to_py)
});

callback!(deepcopy, |arguments| {
    let memo = match arguments.some(1) {
        Some(memo) if reduce::is_dict(memo) => Kept::new(memo),
        Some(_) => return Err(type_error("deepcopy() needs a dict as its memo")),
        None => Kept::new(new_dict()),
    };
    deepcopy_value(arguments.get(0)?, memo.get()).map(Obj::to_py)
});

/// What an object says about itself, from the first way that it has.
fn reduced(object: Obj, kind: &str) -> PyResult<Obj> {
    if let Some(reducer) = reduce::registered(object)? {
        return reducer.call(&[object.to_py()]);
    }
    let has_reduce_ex = object
        .lookup(c"__reduce_ex__")?
        .is_some_and(|hook| !hook.is_none());
    if has_reduce_ex {
        return reduce::reduce(object, 4);
    }
    if let Some(hook) = object.lookup(c"__reduce__")? {
        return hook.call(&[]);
    }
    let class = type_object(object.type_id()).str()?;
    let message = format!(
        "un({kind})copyable object of type {}",
        class.string().unwrap_or_default()
    );
    Err(copy_error(&message))
}

fn copy_error(message: &str) -> Raised {
    let class = module(c"copy").and_then(|copy| copy.dict_attribute(c"Error"));
    match class.map(|class| class.call(&[Py::from(message)])) {
        Some(Ok(error)) => raise_object(error),
        Some(Err(raised)) => raised,
        None => type_error(message),
    }
}

/// Build the copy of `original` from the answer of its `__reduce_ex__`. Only a
/// deep copy has a memo.
fn reconstruct(original: Obj, answer: Obj, memo: Option<Obj>) -> PyResult<Obj> {
    if answer.is_str() {
        return Ok(original);
    }
    let parts = answer.sequence().ok_or_else(|| {
        type_error(&format!(
            "Value after * must be an iterable, not {}",
            answer.type_name()
        ))
    })?;
    let [function, arguments, rest @ ..] = parts.as_slice() else {
        return Err(type_error(
            "_reconstruct() missing 1 required positional argument: 'args'",
        ));
    };
    if rest.len() > 3 {
        return Err(type_error(&format!(
            "_reconstruct() takes from 4 to 7 positional arguments but {} were given",
            parts.len().saturating_add(2)
        )));
    }
    let part = |index: usize| rest.get(index).copied().filter(|part| !part.is_none());
    let deep = |value: Obj| memo.map_or(Ok(value), |memo| deepcopy_value(value, memo));

    let given = Kept::new(new_list());
    arguments.for_each(|argument| {
        append(&given.get(), &deep(argument)?);
        Ok(())
    })?;
    let given = given.get().sequence().unwrap_or_default();
    let created = function.call(&given.into_iter().map(Obj::to_py).collect::<Vec<_>>())?;
    let result = Kept::new(created);
    if let Some(memo) = memo {
        // The state can lead back to the object.
        set_item(memo, identity(original)?, result.get())?;
    }
    if let Some(state) = part(0) {
        let state = Kept::new(deep(state)?);
        set_state(result.get(), state.get())?;
    }
    if let Some(items) = part(1) {
        items.for_each(|item| {
            let item = Kept::new(deep(item)?);
            result
                .get()
                .call_method(c"append", &[item.get().to_py()])
                .map(|_| ())
        })?;
    }
    if let Some(pairs) = part(2) {
        pairs.for_each(|pair| {
            let (Some(key), Some(value), None) = (pair.item(0), pair.item(1), pair.item(2)) else {
                return Err(type_error(&format!(
                    "cannot unpack non-iterable {} object",
                    pair.type_name()
                )));
            };
            let key = Kept::new(deep(key)?);
            let value = Kept::new(deep(value)?);
            result
                .get()
                .call_method(c"__setitem__", &[key.get().to_py(), value.get().to_py()])
                .map(|_| ())
        })?;
    }
    Ok(result.get())
}

fn set_state(target: Obj, state: Obj) -> PyResult<()> {
    if let Some(hook) = target.lookup(c"__setstate__")? {
        return hook.call(&[state.to_py()]).map(|_| ());
    }
    let parts = match state.sequence() {
        Some(parts) if parts.len() == 2 && state.is(ffi::py_PredefinedType_tp_tuple) => parts,
        _ => vec![state],
    };
    if let Some(attributes) = parts.first().filter(|part| !part.is_none()) {
        if attributes.is(ffi::py_PredefinedType_tp_dict) {
            reduce::update_attributes(target, *attributes)?;
        } else {
            let names = Kept::new(target.attribute(c"__dict__")?);
            names.get().call_method(c"update", &[attributes.to_py()])?;
        }
    }
    if let Some(slots) = parts.get(1).filter(|part| !part.is_none()) {
        reduce::set_slots(target, *slots)?;
    }
    Ok(())
}

fn is_exactly(value: Obj, names: &[&'static CStr]) -> bool {
    let class = Some(value.type_id());
    names
        .iter()
        .any(|name| builtin(name).and_then(|class| class.as_type()) == class)
}

/// Values that a copy shares with the original.
fn is_shared(value: Obj) -> bool {
    // SAFETY: the value is initialized. Numbers and singletons live in it.
    let on_heap = unsafe { (*value.raw()).is_ptr };
    !on_heap
        || [
            ffi::py_PredefinedType_tp_str,
            ffi::py_PredefinedType_tp_bytes,
            ffi::py_PredefinedType_tp_type,
            ffi::py_PredefinedType_tp_function,
            ffi::py_PredefinedType_tp_nativefunc,
            ffi::py_PredefinedType_tp_property,
            ffi::py_PredefinedType_tp_range,
        ]
        .into_iter()
        .any(|shared| value.is(shared))
}

/// The key of an object in the memo, which is what `id()` gives.
#[expect(
    clippy::cast_possible_wrap,
    clippy::as_conversions,
    reason = "id() reinterprets the address as a signed 64-bit integer too."
)]
fn identity(object: Obj) -> PyResult<Obj> {
    // SAFETY: `is_shared` took every value that is not a heap object.
    let address = unsafe { (*object.raw()).__bindgen_anon_1._obj }.addr();
    Kept::build(&Py::Int(address as i64)).map(|key| key.get())
}

fn recall(memo: Obj, original: Obj) -> PyResult<Option<Obj>> {
    let key = identity(original)?;
    // SAFETY: the memo is a rooted dict and an integer key runs no hooks.
    match unsafe { ffi::py_dict_getitem(memo.raw(), key.raw()) } {
        0 => Ok(None),
        // SAFETY: a hit initializes the return register.
        1 => Ok(Some(unsafe { Obj::read(ffi::py_retval()) })),
        _ => Err(Raised),
    }
}

fn remember(memo: Obj, original: Obj, copied: Obj) -> PyResult<()> {
    set_item(memo, identity(original)?, copied)?;
    // Keep the original alive, so that no other object takes its identity.
    let originals = if let Some(originals) = recall(memo, memo)? {
        originals
    } else {
        let originals = Kept::build(&Py::List(Vec::new()))?;
        set_item(memo, identity(memo)?, originals.get())?;
        originals.get()
    };
    originals.value().list_append(original.value());
    Ok(())
}

fn set_item(dict: Obj, key: Obj, value: Obj) -> PyResult<()> {
    if dict.value().dict_set(key.value(), value.value()) {
        Ok(())
    } else {
        Err(Raised)
    }
}

/// Copy `value` and everything it contains. The caller roots the result.
fn deepcopy_value(value: Obj, memo: Obj) -> PyResult<Obj> {
    // CPython runs `deepcopy` in Python, with two calls for each level.
    let shared = is_shared(value);
    let frames = 2;
    // SAFETY: the VM is active; a failed call leaves `RecursionError` pending.
    if !unsafe { ffi::py_enterrecursion(0, frames, c"".as_ptr()) } {
        return Err(Raised);
    }
    let result = if shared {
        Ok(value)
    } else {
        deepcopy_new(value, memo)
    };
    // SAFETY: this ends the call that was counted above.
    unsafe { ffi::py_leaverecursion(0, frames) };
    result
}

/// Copy a value that is not shared, unless `memo` has a copy.
fn deepcopy_new(value: Obj, memo: Obj) -> PyResult<Obj> {
    if let Some(copied) = recall(memo, value)? {
        return Ok(copied);
    }
    // A hook can change the container that holds this value.
    let original = Kept::new(value);
    if value.is(ffi::py_PredefinedType_tp_list) {
        let result = Kept::build(&Py::List(Vec::new()))?;
        remember(memo, value, result.get())?;
        copy_sequence(value, result.get(), memo)?;
        return Ok(result.get());
    }
    if value.is(ffi::py_PredefinedType_tp_tuple) {
        return deepcopy_tuple(value, memo);
    }
    if value.is(ffi::py_PredefinedType_tp_dict) {
        let result = Kept::new(new_dict());
        remember(memo, value, result.get())?;
        // The copy of an item can change this dictionary.
        let items = Roots::new();
        for (key, item) in entries(&value)? {
            items.push(&key);
            items.push(&item);
        }
        let mut index = 0;
        while let (Some(key), Some(item)) = (items.get(index), items.get(index.saturating_add(1))) {
            index = index.saturating_add(2);
            let key = Kept::new(deepcopy_value(key, memo)?);
            let item = Kept::new(deepcopy_value(item, memo)?);
            set_item(result.get(), key.get(), item.get())?;
        }
        return Ok(result.get());
    }
    if value.is(ffi::py_PredefinedType_tp_namedict) {
        let names = Kept::new(value.call_method(c"copy", &[])?);
        let result = Kept::new(deepcopy_value(names.get(), memo)?);
        remember(memo, value, result.get())?;
        return Ok(result.get());
    }
    let result = if value.is(ffi::py_PredefinedType_tp_boundmethod) {
        let receiver = Kept::new(value.attribute(c"__self__")?);
        let receiver = Kept::new(deepcopy_value(receiver.get(), memo)?);
        let function = Kept::new(value.attribute(c"__func__")?);
        type_object(value.type_id()).call(&[function.get().to_py(), receiver.get().to_py()])?
    } else if value.as_type().is_some() {
        value
    } else if let Some(hook) = value.lookup(c"__deepcopy__")? {
        hook.call(&[memo.to_py()])?
    } else {
        let answer = Kept::new(reduced(value, "deep")?);
        reconstruct(value, answer.get(), Some(memo))?
    };
    let result = Kept::new(result);
    if !result.get().value().is_identical(original.get().value()) {
        remember(memo, value, result.get())?;
    }
    Ok(result.get())
}

/// Append a deep copy of each item of `source` to `result`.
fn copy_sequence(source: Obj, result: Obj, memo: Obj) -> PyResult<()> {
    let mut index = 0;
    while let Some(item) = source.item(index) {
        let copied = deepcopy_value(item, memo)?;
        result.value().list_append(copied.value());
        index = index.saturating_add(1);
    }
    Ok(())
}

fn deepcopy_tuple(value: Obj, memo: Obj) -> PyResult<Obj> {
    let copies = Kept::build(&Py::List(Vec::new()))?;
    copy_sequence(value, copies.get(), memo)?;
    // A tuple that contains itself through a list was copied on the way.
    if let Some(copied) = recall(memo, value)? {
        return Ok(copied);
    }
    let items = copies.get().sequence().unwrap_or_default();
    let unchanged = value
        .sequence()
        .unwrap_or_default()
        .iter()
        .zip(&items)
        .all(|(before, after)| before.value().is_identical(after.value()));
    if unchanged {
        return Ok(value);
    }
    let result = Kept::build(&Py::Tuple(items.into_iter().map(Obj::to_py).collect()))?;
    remember(memo, value, result.get())?;
    Ok(result.get())
}
