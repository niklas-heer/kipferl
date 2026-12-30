use std::ffi::{CString, c_void};

use kipferl_pocketpy_sys as ffi;

use super::bytearray;
use super::py_api::{
    Kept, Obj, Py, PyResult, Raised, attempt, builtin, callback, module, new_type, object_type,
    type_error, type_object,
};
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
    if is_shared(object) || object.is(ffi::py_PredefinedType_tp_tuple) {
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
        let result = new_dict();
        copy_items(object, &Copier::Shallow, |key, value| {
            set_item(result.get(), key, value)
        })?;
        return Ok(result.get().to_py());
    }
    if object.is(ffi::py_PredefinedType_tp_namedict) {
        // The names of an object are a dict in CPython.
        return object.call_method(c"copy", &[]).map(Obj::to_py);
    }
    if let Some(hook) = object.lookup(c"__copy__")? {
        return hook.call(&[]).map(Obj::to_py);
    }
    if let Some(result) = copy_instance(object, &Copier::Shallow)? {
        return Ok(result.to_py());
    }
    // Native types such as `bytearray` copy through their constructor.
    let class = type_object(object.type_id());
    attempt_type_error(|| class.call(&[object.to_py()]))?
        .map(Obj::to_py)
        .ok_or_else(|| type_error("object does not support copy"))
});

callback!(deepcopy, |arguments| {
    let memo = match arguments.some(1) {
        Some(memo) if memo.is(ffi::py_PredefinedType_tp_dict) => Kept::new(memo),
        Some(_) => return Err(type_error("deepcopy() needs a dict as its memo")),
        None => new_dict(),
    };
    deepcopy_value(arguments.get(0)?, memo.get()).map(Obj::to_py)
});

/// How the parts of an object are copied.
enum Copier {
    Shallow,
    /// The dictionary from the identity of an object to its copy, which the
    /// `__deepcopy__` methods share.
    Deep(Obj),
}

impl Copier {
    fn copy(&self, value: Obj) -> PyResult<Obj> {
        match self {
            Self::Shallow => Ok(value),
            Self::Deep(memo) => deepcopy_value(value, *memo),
        }
    }

    fn remember(&self, original: Obj, copied: Obj) -> PyResult<()> {
        match self {
            Self::Shallow => Ok(()),
            Self::Deep(memo) => remember(*memo, original, copied),
        }
    }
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
            ffi::py_PredefinedType_tp_boundmethod,
            ffi::py_PredefinedType_tp_range,
        ]
        .into_iter()
        .any(|shared| value.is(shared))
}

fn new_dict() -> Kept {
    // SAFETY: the return register is writable and holds the dict afterwards.
    Kept::new(unsafe {
        ffi::py_newdict(ffi::py_retval());
        Obj::read(ffi::py_retval())
    })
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
    // CPython runs `deepcopy` in Python: four calls for an instance and two for anything else.
    let shared = is_shared(value);
    let is_builtin = shared
        || value.is(ffi::py_PredefinedType_tp_list)
        || value.is(ffi::py_PredefinedType_tp_tuple)
        || value.is(ffi::py_PredefinedType_tp_dict);
    let frames = if is_builtin { 2 } else { 4 };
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
    let copier = Copier::Deep(memo);
    if value.is(ffi::py_PredefinedType_tp_dict) {
        let result = new_dict();
        remember(memo, value, result.get())?;
        copy_items(value, &copier, |key, item| {
            set_item(result.get(), key, item)
        })?;
        return Ok(result.get());
    }
    if value.is(ffi::py_PredefinedType_tp_namedict) {
        let names = Kept::new(value.call_method(c"copy", &[])?);
        let result = Kept::new(deepcopy_value(names.get(), memo)?);
        remember(memo, value, result.get())?;
        return Ok(result.get());
    }
    let result = if let Some(hook) = value.lookup(c"__deepcopy__")? {
        hook.call(&[memo.to_py()])?
    } else if let Some(result) = copy_instance(value, &copier)? {
        return Ok(result);
    } else if bytearray::is_bytearray(value.value()) {
        type_object(value.type_id()).call(&[value.to_py()])?
    } else {
        // Modules, files and compiled patterns have no content to copy.
        return Ok(original.get());
    };
    let result = Kept::new(result);
    remember(memo, value, result.get())?;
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

unsafe extern "C" fn append_item(
    key: ffi::py_Ref,
    value: ffi::py_Ref,
    context: *mut c_void,
) -> bool {
    // SAFETY: `py_dict_apply` calls this synchronously with live entries and the
    // rooted list of `copy_items`. Appending runs no Python code.
    let (items, key, value) = unsafe {
        (
            &*context.cast::<Obj>(),
            Value::from_raw(key),
            Value::from_raw(value),
        )
    };
    items.value().list_append(key);
    items.value().list_append(value);
    true
}

/// Pass a copy of each key and value of `source`, a dict, to `store`.
fn copy_items(
    source: Obj,
    copier: &Copier,
    mut store: impl FnMut(Obj, Obj) -> PyResult<()>,
) -> PyResult<()> {
    let items = Kept::build(&Py::List(Vec::new()))?;
    let mut list = items.get();
    // SAFETY: the source is a dict or an instance of a subclass, and the callback
    // only appends to the rooted list, which `list` keeps a copy of.
    if !unsafe {
        ffi::py_dict_apply(
            source.raw(),
            Some(append_item),
            (&raw mut list).cast::<c_void>(),
        )
    } {
        return Err(Raised);
    }
    let mut index = 0_usize;
    while let (Some(key), Some(value)) = (list.item(index), list.item(index.saturating_add(1))) {
        let key = Kept::new(copier.copy(key)?);
        let value = Kept::new(copier.copy(value)?);
        store(key.get(), value.get())?;
        index = index.saturating_add(2);
    }
    Ok(())
}

/// Copy an instance of a class: its attributes, and the items of a subclass of
/// `dict` or the arguments of an exception. `None` for other native types.
fn copy_instance(object: Obj, copier: &Copier) -> PyResult<Option<Obj>> {
    let class = type_object(object.type_id());
    let is_dict = object.is_instance(predefined_type(ffi::py_PredefinedType_tp_dict));
    let created = if object.is_instance(predefined_type(ffi::py_PredefinedType_tp_BaseException)) {
        let arguments = Kept::new(object.attribute(c"args")?);
        let arguments = Kept::new(copier.copy(arguments.get())?);
        let arguments = arguments.get().sequence().unwrap_or_default();
        class.call(&arguments.into_iter().map(Obj::to_py).collect::<Vec<_>>())?
    } else if is_dict {
        class.attribute(c"__new__")?.call(&[class.to_py()])?
    } else {
        // `object.__new__` refuses the classes that have native state.
        let new = type_object(object_type()).attribute(c"__new__")?;
        match attempt_type_error(|| new.call(&[class.to_py()]))? {
            Some(created) => created,
            None => return Ok(None),
        }
    };
    let result = Kept::new(created);
    copier.remember(object, result.get())?;

    let is_set = [c"set", c"frozenset"]
        .into_iter()
        .filter_map(|name| builtin(name)?.as_type())
        .any(|class| object.is_instance(class));
    // An instance of a class made in Rust has no `__dict__`.
    let attributes = attempt(
        predefined_type(ffi::py_PredefinedType_tp_AttributeError),
        || object.attribute(c"__dict__"),
    )?;
    if let Some(attributes) = attributes {
        let attributes = Kept::new(attributes);
        let entries = Kept::new(attributes.get().call_method(c"items", &[])?);
        let list = type_object(predefined_type(ffi::py_PredefinedType_tp_list));
        let entries = Kept::new(list.call(&[entries.get().to_py()])?);
        let mut index = 0;
        while let Some(entry) = entries.get().item(index) {
            index = index.saturating_add(1);
            let (Some(name), Some(value)) = (entry.item(0), entry.item(1)) else {
                continue;
            };
            let Some(name) = name.str_bytes().and_then(|name| CString::new(name).ok()) else {
                continue;
            };
            // The members of a set are in an attribute of it, so they are copied.
            let value = if is_set && value.is(ffi::py_PredefinedType_tp_dict) {
                let members = new_dict();
                copy_items(value, copier, |key, value| {
                    set_item(members.get(), key, value)
                })?;
                members.get()
            } else {
                copier.copy(value)?
            };
            result.get().set_dict(&name, &value.to_py())?;
        }
    }
    if is_dict {
        copy_items(object, copier, |key, value| {
            result
                .get()
                .call_method(c"__setitem__", &[key.to_py(), value.to_py()])
                .map(|_| ())
        })?;
    }
    Ok(Some(result.get()))
}

fn attempt_type_error(operation: impl FnOnce() -> PyResult<Obj>) -> PyResult<Option<Obj>> {
    attempt(
        predefined_type(ffi::py_PredefinedType_tp_TypeError),
        operation,
    )
}
