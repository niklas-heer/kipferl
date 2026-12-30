//! What an object says about itself to `copy` and `pickle`: the methods
//! `__reduce_ex__`, `__reduce__` and `__getstate__` of `object`, and the order
//! in which `CPython` asks for them.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;

use kipferl_pocketpy_sys as ffi;

use super::bytearray;
use super::py_api::{
    self, Args, Kept, Obj, Py, PyResult, attempt, builtin, callback, held_type, method, module,
    object_type, run_python_asset, type_error, type_object, value_error,
};
use super::py_containers::{Names, entries, insert, new_dict, none};
use crate::native::{NativeModule, NativeModuleKind, predefined_type};

unsafe extern "C" {
    fn py_tpfindname(value_type: ffi::py_Type, name: ffi::py_Name) -> ffi::py_ItemRef;
}

const REDUCE_EX: &CStr = c"__reduce_ex__";
const REDUCE: &CStr = c"__reduce__";
const GET_STATE: &CStr = c"__getstate__";
const GET_ATTRIBUTE: &CStr = c"__getattribute__";

/// The methods of `object`, to tell a class that has its own ones.
#[derive(Clone, Copy)]
struct Defaults {
    reduce_ex: Obj,
    reduce: Obj,
    get_state: Obj,
    get_attribute: Obj,
}

thread_local! {
    static DEFAULTS: Cell<Option<Defaults>> = const { Cell::new(None) };
    /// Whether instances of a class hold data that only native code knows.
    static OPAQUE: RefCell<HashMap<ffi::py_Type, bool>> = RefCell::new(HashMap::new());
}

/// `copyreg`, the functions for classes that cannot tell it themselves.
pub(super) const MODULE: NativeModule = NativeModule {
    name: c"copyreg",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(|_| {
        if let Some(module) = module(c"copyreg") {
            run_python_asset!(module, c"copyreg", "python/copyreg.py");
        }
    }),
};

/// Give `object` its methods.
pub fn register() {
    // Every program runs this at its start, and a signature takes time to read.
    method(object_type(), REDUCE_EX, object_reduce_ex);
    method(object_type(), REDUCE, object_reduce);
    method(object_type(), GET_STATE, object_get_state);
    let exception = predefined_type(ffi::py_PredefinedType_tp_BaseException);
    method(exception, c"__setstate__", exception_set_state);
    if let (Some(reduce_ex), Some(reduce), Some(get_state), Some(get_attribute)) = (
        find(object_type(), REDUCE_EX),
        find(object_type(), REDUCE),
        find(object_type(), GET_STATE),
        find(object_type(), GET_ATTRIBUTE),
    ) {
        DEFAULTS.set(Some(Defaults {
            reduce_ex,
            reduce,
            get_state,
            get_attribute,
        }));
    }
}

/// Check the number of arguments after `self`, which is none or one.
fn check_count(arguments: &Args, name: &str, takes_one: bool) -> PyResult<()> {
    let given = arguments.len().saturating_sub(1);
    if given == usize::from(takes_one) {
        return Ok(());
    }
    let wanted = if takes_one {
        "exactly one argument"
    } else {
        "no arguments"
    };
    Err(type_error(&format!(
        "{name}() takes {wanted} ({given} given)"
    )))
}

callback!(object_reduce_ex, |arguments: &Args| {
    check_count(arguments, "object.__reduce_ex__", true)?;
    let protocol = arguments.get(1)?.index()?;
    default_reduce_ex(arguments.get(0)?, protocol, State::Dict).map(Obj::to_py)
});

callback!(object_reduce, |arguments: &Args| {
    check_count(arguments, "object.__reduce__", false)?;
    default_reduce(arguments.get(0)?, 0, State::Dict).map(Obj::to_py)
});

callback!(object_get_state, |arguments: &Args| {
    check_count(arguments, "object.__getstate__", false)?;
    default_state(arguments.get(0)?, false, State::Dict).map(Obj::to_py)
});

callback!(exception_set_state, |arguments: &Args| {
    check_count(arguments, "BaseException.__setstate__", true)?;
    let state = arguments.get(1)?;
    if is_dict(state) {
        set_slots(arguments.get(0)?, state)?;
    } else if !state.is_none() {
        return Err(type_error("state is not a dictionary"));
    }
    Ok(Py::None)
});

/// An attribute of a class or one of its bases, without calling any hooks.
fn find(value_type: ffi::py_Type, name: &CStr) -> Option<Obj> {
    // SAFETY: the VM is active and the name is NUL-terminated.
    find_name(value_type, unsafe { ffi::py_name(name.as_ptr()) })
}

/// The same for a name that the engine already knows.
pub fn find_name(value_type: ffi::py_Type, name: ffi::py_Name) -> Option<Obj> {
    // SAFETY: the type is live and the name comes from the engine. A non-null
    // reference points to an initialized value.
    unsafe {
        let found = py_tpfindname(value_type, name);
        (!found.is_null()).then(|| Obj::read(found))
    }
}

/// Whether the class of `object` has this method from `object` itself.
fn is_inherited(object: Obj, name: &CStr, default: fn(&Defaults) -> Obj) -> bool {
    let (Some(found), Some(defaults)) = (find(object.type_id(), name), DEFAULTS.get()) else {
        return false;
    };
    found.value().is_identical(default(&defaults).value())
}

/// Whether looking up this method on `object` gives the one of `object` itself,
/// so that no lookup is needed. A class can answer lookups in its own way.
fn is_default(object: Obj, name: &CStr, default: fn(&Defaults) -> Obj) -> bool {
    is_inherited(object, name, default)
        && is_inherited(object, GET_ATTRIBUTE, |defaults| defaults.get_attribute)
        && object.dict_attribute(name).is_none()
}

/// The function that `copyreg.pickle()` registered for the class of `object`.
/// Without the module, no program has registered one.
pub fn registered(object: Obj) -> PyResult<Option<Obj>> {
    let table = module(c"copyreg").and_then(|module| module.dict_attribute(c"dispatch_table"));
    table.map_or(Ok(None), |table| look_up(table, object))
}

/// The entry for the class of `object` in a dispatch table.
pub fn look_up(table: Obj, object: Obj) -> PyResult<Option<Obj>> {
    let class = type_object(object.type_id());
    if !table.is(ffi::py_PredefinedType_tp_dict) {
        let missing = predefined_type(ffi::py_PredefinedType_tp_KeyError);
        return attempt(missing, || {
            table.call_method(c"__getitem__", &[class.to_py()])
        });
    }
    // SAFETY: the table is a dict; a class as the key runs no Python code.
    match unsafe { ffi::py_dict_getitem(table.raw(), class.raw()) } {
        0 => Ok(None),
        // SAFETY: a hit initializes the return register.
        1 => Ok(Some(unsafe { Obj::read(ffi::py_retval()) })),
        _ => Err(py_api::Raised),
    }
}

/// `object.__reduce_ex__(protocol)`, with the method that the object has. The
/// caller must keep the result alive.
pub fn reduce(object: Obj, protocol: i64) -> PyResult<Obj> {
    reduce_plain(object, protocol)?
        .map_or_else(|| object.call_method(REDUCE_EX, &[Py::Int(protocol)]), Ok)
}

/// The same for an object that has the method of `object`. The state can be the
/// names of the object itself, so that hooks which change them are noticed.
pub fn reduce_plain(object: Obj, protocol: i64) -> PyResult<Option<Obj>> {
    if !is_default(object, REDUCE_EX, |defaults| defaults.reduce_ex) {
        return Ok(None);
    }
    default_reduce_ex(object, protocol, State::Live).map(Some)
}

/// What the default state of an object is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// A dict of its own, for programs.
    Dict,
    /// What `vars()` gives, if that is all of the state.
    Live,
}

fn default_reduce_ex(object: Obj, protocol: i64, kind: State) -> PyResult<Obj> {
    if is_default(object, REDUCE, |defaults| defaults.reduce) {
        return default_reduce(object, protocol, kind);
    }
    let method = Kept::new(object.attribute(REDUCE)?);
    if is_inherited(object, REDUCE, |defaults| defaults.reduce) {
        // Only a method of the class counts here.
        return default_reduce(object, protocol, kind);
    }
    method.get().call(&[])
}

fn is_builtin_instance(object: Obj, names: &[&'static CStr]) -> bool {
    names
        .iter()
        .filter_map(|name| builtin(name)?.as_type())
        .any(|class| object.is_instance(class))
}

pub fn is_set(object: Obj) -> bool {
    is_builtin_instance(object, &[c"set", c"frozenset"])
}

pub fn is_complex(object: Obj) -> bool {
    object.type_name() == "complex"
}

pub fn is_dict(object: Obj) -> bool {
    object.is_instance(predefined_type(ffi::py_PredefinedType_tp_dict))
}

fn tuple(items: Vec<Py>) -> PyResult<Obj> {
    Kept::build(&Py::Tuple(items)).map(|kept| kept.get())
}

fn default_reduce(object: Obj, protocol: i64, kind: State) -> PyResult<Obj> {
    let class = type_object(object.type_id());
    if object.is_instance(predefined_type(ffi::py_PredefinedType_tp_BaseException)) {
        return reduce_exception(object, class);
    }
    if is_set(object) {
        let list = type_object(predefined_type(ffi::py_PredefinedType_tp_list));
        let members = Kept::new(list.call(&[object.to_py()])?);
        let state = Kept::new(own_state(object, false, State::Dict)?);
        return tuple(vec![
            class.to_py(),
            Py::Tuple(vec![members.get().to_py()]),
            state.get().to_py(),
        ]);
    }
    if let Some(arguments) = constructor_arguments(object, protocol)? {
        // The name `complex` is a function that makes the class.
        let maker = if is_complex(object) {
            builtin(c"complex").unwrap_or(class)
        } else {
            class
        };
        return tuple(vec![maker.to_py(), Py::Tuple(arguments)]);
    }
    for singleton in [c"Ellipsis", c"NotImplemented"] {
        if builtin(singleton).is_some_and(|value| value.type_id() == object.type_id()) {
            return Kept::build(&Py::from(singleton.to_string_lossy().into_owned()))
                .map(|name| name.get());
        }
    }
    if object.is(ffi::py_PredefinedType_tp_boundmethod) {
        let receiver = Kept::new(object.attribute(c"__self__")?);
        let name = Kept::new(object.attribute(c"__name__")?);
        let getattr = builtin(c"getattr").map_or(Py::None, Obj::to_py);
        let arguments = Py::Tuple(vec![receiver.get().to_py(), name.get().to_py()]);
        return tuple(vec![getattr, arguments]);
    }
    if object.is(ffi::py_PredefinedType_tp_nativefunc) {
        return object.attribute(c"__qualname__");
    }
    if object.type_name() == "types.UnionType" {
        return py_api::import(c"copyreg")?.call_method(c"pickle_union", &[object.to_py()]);
    }
    if object.type_name() == "array2d" {
        return py_api::import(c"copyreg")?.call_method(c"_reduce_array2d", &[object.to_py()]);
    }
    if !is_dict(object)
        && is_opaque(object.type_id())?
        && let Some(name) = class.lookup(c"__module__")?
        && name.string().as_deref() == Some("vmath")
    {
        return py_api::import(c"copyreg")?.call_method(c"_reduce_vector", &[object.to_py()]);
    }
    if protocol < 2 {
        if !is_dict(object) && is_opaque(object.type_id())? {
            return Err(refuse(object, protocol));
        }
        let copyreg = py_api::import(c"copyreg")?;
        let answer = copyreg.call_method(c"_reduce_ex", &[object.to_py(), Py::Int(protocol)])?;
        if kind == State::Live
            && let Some([function, arguments, _]) = answer.sequence().as_deref()
            && is_default(object, GET_STATE, |defaults| defaults.get_state)
            && let Some(names) = live_names(object)?
        {
            let answer = Kept::new(answer);
            let result = tuple(vec![function.to_py(), arguments.to_py(), names.to_py()])?;
            drop(answer);
            return Ok(result);
        }
        return Ok(answer);
    }
    reduce_new_object(object, class, kind)
}

/// The arguments that build an equal value of a small built-in type.
fn constructor_arguments(object: Obj, protocol: i64) -> PyResult<Option<Vec<Py>>> {
    if bytearray::is_bytearray(object.value()) {
        let bytes = object.bytes_like()?;
        return Ok(Some(if bytes.is_empty() {
            Vec::new()
        } else if protocol < 3 {
            // Protocol 2 has no bytes: one character stands for each of them.
            let text: String = bytes.into_iter().map(char::from).collect();
            vec![Py::from(text), Py::from("latin-1")]
        } else {
            vec![Py::Bytes(bytes)]
        }));
    }
    let names: &[&CStr] = if object.is(ffi::py_PredefinedType_tp_range)
        || object.is(ffi::py_PredefinedType_tp_slice)
    {
        &[c"start", c"stop", c"step"]
    } else if is_complex(object) {
        &[c"real", c"imag"]
    } else {
        return Ok(None);
    };
    let mut values = Vec::new();
    for name in names {
        values.push(object.attribute(name)?.to_py());
    }
    Ok(Some(values))
}

/// The names that the engine keeps in the `__dict__` of an object, although
/// `CPython` stores them elsewhere.
fn hidden_names(object: Obj) -> &'static [&'static str] {
    if object.is_instance(predefined_type(ffi::py_PredefinedType_tp_OSError)) {
        &["errno", "strerror", "filename", "filename2"]
    } else if object.is_instance(predefined_type(ffi::py_PredefinedType_tp_ImportError)) {
        &["name", "path"]
    } else if is_set(object) {
        &["_kipferl_items"]
    } else if held_type(object.type_id()).is_some() {
        &["_kipferl_native"]
    } else {
        &[]
    }
}

/// The `__dict__` of `object`. The own `__getattribute__` of a class has no say
/// in this.
fn names_of(object: Obj) -> PyResult<Option<Obj>> {
    let is_usual = is_inherited(object, GET_ATTRIBUTE, |defaults| defaults.get_attribute);
    match DEFAULTS.get() {
        Some(defaults) if !is_usual => {
            let missing = predefined_type(ffi::py_PredefinedType_tp_AttributeError);
            attempt(missing, || {
                defaults
                    .get_attribute
                    .call(&[object.to_py(), Py::from("__dict__")])
            })
        }
        _ => object.lookup(c"__dict__"),
    }
}

/// The names with their values. A name is hidden if `CPython` does not have it.
fn visible_entries(object: Obj, names: Obj) -> PyResult<(Vec<(Obj, Obj)>, bool)> {
    let mut found = match Names::read(names) {
        Some(names) => names.entries(),
        None if names.is(ffi::py_PredefinedType_tp_dict) => entries(&names)?,
        None => {
            let dict = type_object(predefined_type(ffi::py_PredefinedType_tp_dict));
            entries(&dict.call(&[names.to_py()])?)?
        }
    };
    let hidden = hidden_names(object);
    let length = found.len();
    if !hidden.is_empty() {
        found.retain(|(name, _)| {
            name.str_bytes()
                .is_none_or(|name| hidden.iter().all(|hidden| hidden.as_bytes() != name))
        });
    }
    let is_all = found.len() == length;
    Ok((found, is_all))
}

/// The names of `object`, if they are its whole state.
fn live_names(object: Obj) -> PyResult<Option<Obj>> {
    if find(object.type_id(), c"__slots__").is_some() {
        return Ok(None);
    }
    let Some(names) = names_of(object)?.filter(|names| Names::read(*names).is_some()) else {
        return Ok(None);
    };
    let names = Kept::new(names);
    let (found, is_all) = visible_entries(object, names.get())?;
    Ok((is_all && !found.is_empty()).then(|| names.get()))
}

/// A dict with the attributes of `object`, or nothing if it has none.
fn attributes(object: Obj) -> PyResult<Option<Obj>> {
    let Some(names) = names_of(object)? else {
        return Ok(None);
    };
    let names = Kept::new(names);
    let (found, _) = visible_entries(object, names.get())?;
    if found.is_empty() {
        return Ok(None);
    }
    let result = Kept::new(new_dict());
    for (name, value) in found {
        insert(&result.get(), &name, &value)?;
    }
    Ok(Some(result.get()))
}

fn reduce_exception(object: Obj, class: Obj) -> PyResult<Obj> {
    let arguments = Kept::new(object.attribute(c"args")?);
    let mut arguments = arguments.get().sequence().unwrap_or_default();
    if arguments.len() == 2
        && object.is_instance(predefined_type(ffi::py_PredefinedType_tp_OSError))
        && let Some(filename) = object.dict_attribute(c"filename")
        && !filename.is_none()
    {
        // `args` leaves the names of the files out.
        arguments.push(filename);
        if let Some(second) = object.dict_attribute(c"filename2")
            && !second.is_none()
        {
            arguments.push(Kept::build(&Py::None)?.get());
            arguments.push(second);
        }
    }
    let arguments = Kept::build(&Py::Tuple(arguments.into_iter().map(Obj::to_py).collect()))?;
    let mut parts = vec![class.to_py(), arguments.get().to_py()];
    let state = Kept::new(exception_state(object)?);
    if !entries(&state.get())?.is_empty() {
        parts.push(state.get().to_py());
    }
    tuple(parts)
}

/// The attributes of an exception and the fields that its class adds to them.
/// `CPython` leaves out the object of an `AttributeError` and the name of a
/// `NameError`.
fn exception_state(object: Obj) -> PyResult<Obj> {
    let is_a = |class| object.is_instance(predefined_type(class));
    let fields: &[&CStr] = if is_a(ffi::py_PredefinedType_tp_AttributeError) {
        &[c"name", c"args"]
    } else if is_a(ffi::py_PredefinedType_tp_ImportError) {
        &[c"name", c"path"]
    } else {
        &[]
    };
    let state = Kept::new(attributes(object)?.unwrap_or_else(new_dict));
    for field in fields {
        let value = Kept::new(object.attribute(field)?);
        if !value.get().is_none() {
            let name = Kept::build(&Py::from(&*field.to_string_lossy()))?;
            insert(&state.get(), &name.get(), &value.get())?;
        }
    }
    Ok(state.get())
}

/// Whether instances of `value_type` hold data that no attribute shows, such as
/// an open file. `object.__new__` refuses exactly those classes.
fn is_opaque(value_type: ffi::py_Type) -> PyResult<bool> {
    if let Some(known) = OPAQUE.with_borrow(|types| types.get(&value_type).copied()) {
        return Ok(known);
    }
    let new = Kept::new(type_object(object_type()).attribute(c"__new__")?);
    let bases = Kept::new(type_object(value_type).attribute(c"__mro__")?);
    let mut opaque = false;
    for base in bases.get().sequence().unwrap_or_default() {
        if base.as_type() == Some(object_type()) || opaque {
            continue;
        }
        let refused = predefined_type(ffi::py_PredefinedType_tp_TypeError);
        opaque = attempt(refused, || new.get().call(&[base.to_py()]))?.is_none();
    }
    OPAQUE.with_borrow_mut(|types| types.insert(value_type, opaque));
    Ok(opaque)
}

/// The error for a value that has no state to write.
fn refuse(object: Obj, protocol: i64) -> py_api::Raised {
    let file = module(c"_io")
        .and_then(|io| io.dict_attribute(c"_IOBase"))
        .and_then(|class| class.as_type());
    let mut name = object.type_name();
    if protocol < 2 && matches!(name.as_str(), "BytesIO" | "StringIO") {
        return type_error(&format!("cannot pickle '{name}' object"));
    }
    if file.is_some_and(|file| object.is_instance(file)) {
        return type_error(&format!("cannot pickle '{name}' instances"));
    }
    let module = type_object(object.type_id())
        .lookup(c"__module__")
        .ok()
        .flatten()
        .and_then(|module| module.string())
        .filter(|module| protocol >= 2 && module != "builtins" && !name.contains('.'));
    if let Some(module) = module {
        name = format!("{module}.{name}");
    }
    type_error(&format!("cannot pickle '{name}' object"))
}

/// The state of `object` from its own `__getstate__`, or the default one.
fn own_state(object: Obj, required: bool, kind: State) -> PyResult<Obj> {
    if is_default(object, GET_STATE, |defaults| defaults.get_state) {
        default_state(object, required, kind)
    } else {
        object.call_method(GET_STATE, &[])
    }
}

/// The attributes of an object, and the values of its slots as a second dict.
fn default_state(object: Obj, required: bool, kind: State) -> PyResult<Obj> {
    if required && is_opaque(object.type_id())? {
        return Err(refuse(object, 2));
    }
    if kind == State::Live
        && let Some(names) = live_names(object)?
    {
        return Ok(names);
    }
    let state = attributes(object)?;
    let slots = match find(object.type_id(), c"__slots__") {
        Some(_) => slot_values(object, state)?,
        None => None,
    };
    let Some(slots) = slots else {
        return Ok(state.unwrap_or_else(none));
    };
    let state = state.filter(|state| {
        state.is(ffi::py_PredefinedType_tp_dict)
            && entries(state).is_ok_and(|entries| !entries.is_empty())
    });
    tuple(vec![state.map_or(Py::None, Obj::to_py), slots.to_py()])
}

/// Move the values of slots from `state` to a dict of their own, because the
/// engine keeps both in one place.
fn slot_values(object: Obj, state: Option<Obj>) -> PyResult<Option<Obj>> {
    let Some(state) = state else {
        return Ok(None);
    };
    let state = Kept::new(state);
    let copyreg = Kept::new(py_api::import(c"copyreg")?);
    let class = type_object(object.type_id());
    let names = Kept::new(copyreg.get().call_method(c"_slotnames", &[class.to_py()])?);
    let slots = Kept::new(new_dict());
    let mut found = false;
    for name in names.get().sequence().unwrap_or_default() {
        let missing = Kept::build(&Py::None)?;
        let value = state
            .get()
            .call_method(c"pop", &[name.to_py(), missing.get().to_py()])?;
        let is_missing = value.is_none()
            && name
                .str_bytes()
                .and_then(|name| std::ffi::CString::new(name).ok())
                .and_then(|name| object.dict_attribute(&name))
                .is_none();
        if !is_missing {
            insert(&slots.get(), &name, &value)?;
            found = true;
        }
    }
    Ok(found.then(|| slots.get()))
}

/// Import a module by its full name, as an `import` statement does.
pub fn import_module(name: &CStr) -> PyResult<Obj> {
    if let Some(found) = module(name) {
        return Ok(found);
    }
    let import = builtin(c"__import__").ok_or_else(|| type_error("__import__() is missing"))?;
    let names = Py::List(vec![Py::from("*")]);
    let name = Py::Str(name.to_bytes().to_vec());
    import.call(&[name, Py::None, Py::None, names])
}

/// Write to the names of an object without its hooks, as `__dict__.update()`.
pub fn update_attributes(target: Obj, attributes: Obj) -> PyResult<()> {
    let names = Kept::new(target.attribute(c"__dict__")?);
    let items = Names::read(attributes)
        .map_or_else(|| entries(&attributes), |names| Ok(names.entries()))?;
    for (name, value) in items {
        let plain = name
            .str_bytes()
            .and_then(|name| std::ffi::CString::new(name).ok());
        match plain {
            Some(plain) if names.get().is(ffi::py_PredefinedType_tp_namedict) => {
                target.set_dict(&plain, &value.to_py())?;
            }
            _ => {
                names
                    .get()
                    .call_method(c"__setitem__", &[name.to_py(), value.to_py()])?;
            }
        }
    }
    Ok(())
}

/// Set attributes the usual way, for the values of slots.
pub fn set_slots(target: Obj, slots: Obj) -> PyResult<()> {
    let setattr = builtin(c"setattr").ok_or_else(|| type_error("setattr() is missing"))?;
    // A program can give anything here, such as a list.
    let items = Kept::new(slots.call_method(c"items", &[])?);
    items.get().for_each(|item| {
        let (Some(name), Some(value)) = (item.item(0), item.item(1)) else {
            return Err(type_error("the state of slots needs pairs"));
        };
        setattr
            .call(&[target.to_py(), name.to_py(), value.to_py()])
            .map(|_| ())
    })
}

/// The arguments for `__new__`: positional ones, and named ones if there are any.
fn new_arguments(object: Obj) -> PyResult<Option<(Vec<Obj>, Option<Obj>)>> {
    if let Some(given) = object.special(c"__getnewargs_ex__", &[])? {
        let given = Kept::new(given);
        let Some(parts) = given
            .get()
            .is(ffi::py_PredefinedType_tp_tuple)
            .then(|| given.get().sequence().unwrap_or_default())
        else {
            return Err(type_error(&format!(
                "__getnewargs_ex__ should return a tuple, not '{}'",
                given.get().type_name()
            )));
        };
        let [arguments, named] = parts.as_slice() else {
            return Err(value_error(&format!(
                "__getnewargs_ex__ should return a tuple of length 2, not {}",
                parts.len()
            )));
        };
        for (place, part, kind, is_right) in [
            (
                "first",
                arguments,
                "tuple",
                arguments.is(ffi::py_PredefinedType_tp_tuple),
            ),
            (
                "second",
                named,
                "dict",
                named.is(ffi::py_PredefinedType_tp_dict),
            ),
        ] {
            if !is_right {
                return Err(type_error(&format!(
                    "{place} item of the tuple returned by __getnewargs_ex__ must be a {kind}, not '{}'",
                    part.type_name()
                )));
            }
        }
        let named = (!entries(named)?.is_empty()).then_some(*named);
        return Ok(Some((arguments.sequence().unwrap_or_default(), named)));
    }
    let Some(given) = object.special(c"__getnewargs__", &[])? else {
        let is_plain = [
            ffi::py_PredefinedType_tp_int,
            ffi::py_PredefinedType_tp_bool,
            ffi::py_PredefinedType_tp_float,
            ffi::py_PredefinedType_tp_str,
            ffi::py_PredefinedType_tp_bytes,
            ffi::py_PredefinedType_tp_tuple,
        ]
        .into_iter()
        .any(|plain| object.is(plain));
        return Ok(is_plain.then(|| (vec![object], None)));
    };
    if !given.is(ffi::py_PredefinedType_tp_tuple) {
        return Err(type_error(&format!(
            "__getnewargs__ should return a tuple, not '{}'",
            given.type_name()
        )));
    }
    Ok(Some((given.sequence().unwrap_or_default(), None)))
}

fn reduce_new_object(object: Obj, class: Obj, kind: State) -> PyResult<Obj> {
    let given = new_arguments(object)?;
    // The hook gave a tuple that nothing else holds.
    let (arguments, named) = given
        .as_ref()
        .map_or((&[][..], None), |(arguments, named)| {
            (arguments.as_slice(), *named)
        });
    let named = named.map(Kept::new);
    let positional = Kept::build(&Py::Tuple(
        arguments.iter().map(|item| item.to_py()).collect(),
    ))?;
    let is_list = object.is(ffi::py_PredefinedType_tp_list);
    let holds_items = is_dict(object);
    let is_required = given.is_none() && !holds_items && !is_list;
    let state = Kept::new(own_state(object, is_required, kind)?);
    let content = Kept::new(if is_list {
        object
    } else if holds_items {
        object.call_method(c"items", &[])?
    } else {
        none()
    });
    let items = Kept::new(if content.get().is_none() {
        none()
    } else {
        let iter = builtin(c"iter").ok_or_else(|| type_error("iter() is missing"))?;
        iter.call(&[content.get().to_py()])?
    });
    let copyreg = py_api::import(c"copyreg")?;
    let (function, arguments) = if let Some(named) = &named {
        let parts = vec![class.to_py(), positional.get().to_py(), named.get().to_py()];
        (copyreg.attribute(c"__newobj_ex__")?, parts)
    } else {
        let mut parts = vec![class.to_py()];
        let positional = positional.get().sequence().unwrap_or_default();
        parts.extend(positional.into_iter().map(Obj::to_py));
        (copyreg.attribute(c"__newobj__")?, parts)
    };
    tuple(vec![
        function.to_py(),
        Py::Tuple(arguments),
        state.get().to_py(),
        if is_list {
            items.get().to_py()
        } else {
            Py::None
        },
        if is_list {
            Py::None
        } else {
            items.get().to_py()
        },
    ])
}
