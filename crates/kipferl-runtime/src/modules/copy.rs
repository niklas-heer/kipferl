use std::cell::Cell;
use std::ffi::CStr;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    Kept, Obj, Py, PyResult, Raised, attempt, builtin, callback, module, new_type, raise_object,
    type_error, type_object,
};
use super::py_containers::{Names, address, append, entries, insert, integer, new_dict, new_list};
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
    if is_shared(object)
        || is_exactly(object, &[c"tuple", c"frozenset", c"slice"])
        || is_native_method(object)?
    {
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
    let given = arguments.some(1);
    let memo = Kept::new(given.unwrap_or_else(new_dict));
    let memo = Memo {
        object: memo.get(),
        is_plain: memo.get().is(ffi::py_PredefinedType_tp_dict),
        is_known: Cell::new(given.is_some()),
    };
    deepcopy_value(arguments.get(0)?, &memo).map(Obj::to_py)
});

/// What an object says about itself, from the first way that it has.
fn reduced(object: Obj, kind: &str) -> PyResult<Obj> {
    if let Some(reducer) = reduce::registered(object)? {
        return reducer.call(&[object.to_py()]);
    }
    if let Some(answer) = reduce::reduce_plain(object, 4)? {
        return Ok(answer);
    }
    if let Some(hook) = object.lookup(c"__reduce_ex__")?
        && !hook.is_none()
    {
        return hook.call(&[Py::Int(4)]);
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
fn reconstruct(original: Obj, answer: Obj, memo: Option<&Memo>) -> PyResult<Obj> {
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
        memo.set(original, result.get())?;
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
    if target.lookup(c"__setstate__")?.is_some() {
        // CPython asks twice, which the class can notice.
        return target
            .call_method(c"__setstate__", &[state.to_py()])
            .map(|_| ());
    }
    let parts = match state.sequence() {
        Some(parts) if parts.len() == 2 && state.is(ffi::py_PredefinedType_tp_tuple) => parts,
        _ => vec![state],
    };
    if let Some(attributes) = parts.first().filter(|part| !part.is_none()) {
        if attributes.is(ffi::py_PredefinedType_tp_dict) || Names::read(*attributes).is_some() {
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
            ffi::py_PredefinedType_tp_code,
        ]
        .into_iter()
        .any(|shared| value.is(shared))
        || reduce::is_complex(value)
}

/// The classes that are C code in `CPython` and Python code here, by the
/// module and the class in the name of their methods.
const NATIVE_CLASSES: &[(&str, &[&str])] = &[
    ("array", &["array"]),
    ("collections", &["OrderedDict", "defaultdict", "deque"]),
    (
        "datetime",
        &[
            "date",
            "datetime",
            "time",
            "timedelta",
            "timezone",
            "tzinfo",
        ],
    ),
    ("functools", &["partial"]),
    ("io", &["BytesIO", "StringIO"]),
    ("random", &["_Generator"]),
    ("sqlite3", &["Connection", "Cursor", "Row"]),
    ("struct", &["Struct"]),
    ("types", &["SimpleNamespace"]),
];

/// Whether `value` is a method that is native code in `CPython`. Such a method
/// is one value, while a copy of another method has a copy of its object.
fn is_native_method(value: Obj) -> PyResult<bool> {
    if !value.is(ffi::py_PredefinedType_tp_boundmethod) {
        return Ok(false);
    }
    let maker = type_object(predefined_type(ffi::py_PredefinedType_tp_type));
    let class = maker.call(&[value.to_py()])?;
    if class
        .value()
        .is_type_object(ffi::py_PredefinedType_tp_nativefunc)
    {
        return Ok(true);
    }
    let function = Kept::new(value.attribute(c"__func__")?);
    let text = |name: &CStr| -> PyResult<String> {
        let found = function.get().lookup(name)?;
        Ok(found.and_then(|found| found.string()).unwrap_or_default())
    };
    let module = text(c"__module__")?;
    let name = text(c"__qualname__")?;
    Ok(name.split_once('.').is_some_and(|(class, _)| {
        NATIVE_CLASSES
            .iter()
            .any(|(known, classes)| *known == module && classes.contains(&class))
    }))
}

/// The key of an object in the memo, which is what `id()` gives.
#[expect(
    clippy::cast_possible_wrap,
    clippy::as_conversions,
    reason = "id() reinterprets the address as a signed 64-bit integer too."
)]
fn identity(value: Obj) -> PyResult<Obj> {
    if let Some(names) = Names::read(value) {
        // Each `vars(x)` is a new value here and the same dict in CPython. No
        // `id()` is even and negative.
        return Ok(integer((address(&names.owner()) as i64).wrapping_neg()));
    }
    match address(&value) {
        0 => builtin(c"id")
            .ok_or_else(|| type_error("id() is missing"))?
            .call(&[value.to_py()]),
        address => Ok(integer(address as i64)),
    }
}

/// The copies that exist already, by the `id()` of their original.
struct Memo {
    object: Obj,
    /// Whether it is a dict and not another mapping.
    is_plain: bool,
    /// Whether the program can write to it. Without that, it never has a value
    /// that a copy shares with the original, such as a string.
    is_known: Cell<bool>,
}

impl Memo {
    fn get(&self, original: Obj) -> PyResult<Option<Obj>> {
        let key = identity(original)?;
        if !self.is_plain {
            // A value that nothing else is.
            let missing = Kept::new(new_list());
            let found = self
                .object
                .call_method(c"get", &[key.to_py(), missing.get().to_py()])?;
            let is_missing = found.value().is_identical(missing.get().value());
            return Ok((!is_missing).then_some(found));
        }
        // SAFETY: the memo is a rooted dict and an integer key runs no hooks.
        match unsafe { ffi::py_dict_getitem(self.object.raw(), key.raw()) } {
            0 => Ok(None),
            // SAFETY: a hit initializes the return register.
            1 => Ok(Some(unsafe { Obj::read(ffi::py_retval()) })),
            _ => Err(Raised),
        }
    }

    fn set(&self, original: Obj, copied: Obj) -> PyResult<()> {
        let key = identity(original)?;
        if self.is_plain {
            return set_item(self.object, key, copied);
        }
        self.object
            .special(c"__setitem__", &[key, copied])?
            .map(|_| ())
            .ok_or_else(|| {
                type_error(&format!(
                    "'{}' object does not support item assignment",
                    self.object.type_name()
                ))
            })
    }

    fn remember(&self, original: Obj, copied: Obj) -> PyResult<()> {
        self.set(original, copied)?;
        // Keep the original alive, so that no other object takes its identity.
        if let Some(originals) = self.originals()? {
            if originals.is(ffi::py_PredefinedType_tp_list) {
                append(&originals, &original);
                return Ok(());
            }
            return originals
                .call_method(c"append", &[original.to_py()])
                .map(|_| ());
        }
        let originals = Kept::build(&Py::List(vec![original.to_py()]))?;
        self.set(self.object, originals.get())
    }

    fn originals(&self) -> PyResult<Option<Obj>> {
        if self.is_plain {
            return self.get(self.object);
        }
        let key = identity(self.object)?;
        let missing = predefined_type(ffi::py_PredefinedType_tp_KeyError);
        let found = attempt(missing, || self.object.special(c"__getitem__", &[key]))?;
        Ok(found.flatten())
    }
}

fn set_item(dict: Obj, key: Obj, value: Obj) -> PyResult<()> {
    if dict.value().dict_set(key.value(), value.value()) {
        Ok(())
    } else {
        Err(Raised)
    }
}

/// Copy `value` and everything it contains. The caller roots the result.
fn deepcopy_value(value: Obj, memo: &Memo) -> PyResult<Obj> {
    // CPython runs `deepcopy` in Python, with two calls for each level.
    let frames = 2;
    // SAFETY: the VM is active; a failed call leaves `RecursionError` pending.
    if !unsafe { ffi::py_enterrecursion(0, frames, c"".as_ptr()) } {
        return Err(Raised);
    }
    let result = if !is_shared(value) {
        deepcopy_new(value, memo)
    } else if memo.is_known.get() {
        // The program can give another value for it.
        let kept = Kept::new(value);
        memo.get(kept.get())
            .map(|found| found.unwrap_or_else(|| kept.get()))
    } else {
        Ok(value)
    };
    // SAFETY: this ends the call that was counted above.
    unsafe { ffi::py_leaverecursion(0, frames) };
    result
}

/// Copy a value that is not shared, unless `memo` has a copy.
fn deepcopy_new(value: Obj, memo: &Memo) -> PyResult<Obj> {
    // A hook can change the container that holds this value.
    let original = Kept::new(value);
    if let Some(copied) = memo.get(value)? {
        return Ok(copied);
    }
    if value.is(ffi::py_PredefinedType_tp_list) {
        let result = Kept::build(&Py::List(Vec::new()))?;
        memo.set(value, result.get())?;
        copy_sequence(value, result.get(), memo)?;
        memo.remember(value, result.get())?;
        return Ok(result.get());
    }
    if value.is(ffi::py_PredefinedType_tp_tuple) {
        return deepcopy_tuple(value, memo);
    }
    if value.is(ffi::py_PredefinedType_tp_dict) {
        let result = Kept::new(new_dict());
        memo.set(value, result.get())?;
        // The iterator notices when a hook adds or removes a key.
        let items = Kept::new(value.call_method(c"items", &[])?);
        items.get().for_each(|item| {
            let item = Kept::new(item);
            let (Some(key), Some(value)) = (item.get().item(0), item.get().item(1)) else {
                return Err(type_error("the items of a dict need pairs"));
            };
            copy_pair(key, value, result.get(), memo)
        })?;
        memo.remember(value, result.get())?;
        return Ok(result.get());
    }
    if let Some(names) = Names::read(value) {
        let result = Kept::new(new_dict());
        memo.set(value, result.get())?;
        copy_names(names, result.get(), memo)?;
        memo.remember(value, result.get())?;
        return Ok(result.get());
    }
    let result = if value.is(ffi::py_PredefinedType_tp_boundmethod) {
        if is_native_method(value)? {
            value
        } else {
            let receiver = Kept::new(value.attribute(c"__self__")?);
            let receiver = Kept::new(deepcopy_value(receiver.get(), memo)?);
            let function = Kept::new(value.attribute(c"__func__")?);
            type_object(value.type_id()).call(&[function.get().to_py(), receiver.get().to_py()])?
        }
    } else if value.as_type().is_some() {
        value
    } else if let Some(hook) = value.lookup(c"__deepcopy__")? {
        memo.is_known.set(true);
        hook.call(&[memo.object.to_py()])?
    } else {
        let answer = Kept::new(reduced(value, "deep")?);
        reconstruct(value, answer.get(), Some(memo))?
    };
    let result = Kept::new(result);
    if !result.get().value().is_identical(original.get().value()) {
        memo.remember(value, result.get())?;
    }
    Ok(result.get())
}

/// Add a deep copy of an item to `result`. The value comes first, as in the
/// assignment `result[deepcopy(key)] = deepcopy(value)`.
fn copy_pair(key: Obj, value: Obj, result: Obj, memo: &Memo) -> PyResult<()> {
    let value = Kept::new(deepcopy_value(value, memo)?);
    let key = Kept::new(deepcopy_value(key, memo)?);
    set_item(result, key.get(), value.get())
}

/// Copy the names of an object. A hook can change them on the way.
fn copy_names(source: Names, result: Obj, memo: &Memo) -> PyResult<()> {
    let entries = source.entries();
    for (name, _) in &entries {
        // The engine never frees the text of a name.
        copy_pair(*name, source.value(*name)?, result, memo)?;
    }
    source.check_length(entries.len())
}

/// Append a deep copy of each item of `source` to `result`.
fn copy_sequence(source: Obj, result: Obj, memo: &Memo) -> PyResult<()> {
    let mut index = 0;
    while let Some(item) = source.item(index) {
        let copied = deepcopy_value(item, memo)?;
        result.value().list_append(copied.value());
        index = index.saturating_add(1);
    }
    Ok(())
}

fn deepcopy_tuple(value: Obj, memo: &Memo) -> PyResult<Obj> {
    let copies = Kept::build(&Py::List(Vec::new()))?;
    copy_sequence(value, copies.get(), memo)?;
    // A tuple that contains itself through a list was copied on the way.
    if let Some(copied) = memo.get(value)? {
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
    memo.remember(value, result.get())?;
    Ok(result.get())
}
