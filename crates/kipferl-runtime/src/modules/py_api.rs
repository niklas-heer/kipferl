//! A small safe layer over the `PocketPy` C API for native modules that return
//! nested results, raise rich exceptions, or keep state in native objects.
//!
//! Garbage collection only runs when the interpreter calls a function or when
//! `collect` is called. Values built here are therefore safe to hold by copy
//! until control returns to Python code, which `call` and its relatives do:
//! copy a value into a `Kept` root before such a call when it is still needed
//! afterwards.
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;
use std::slice;

use kipferl_pocketpy_sys as ffi;

use crate::native::{Callback, Value, predefined_type};

#[repr(C)]
pub struct Callbacks {
    importfile: Option<unsafe extern "C" fn(*const c_char, *mut c_int) -> *mut c_char>,
    lazyimport: Option<unsafe extern "C" fn(*const c_char) -> ffi::py_GlobalRef>,
    print: Option<unsafe extern "C" fn(*const c_char)>,
    flush: Option<unsafe extern "C" fn()>,
    getchr: Option<unsafe extern "C" fn() -> c_int>,
}

pub type TraceFunction = unsafe extern "C" fn(*mut c_void, c_int);

unsafe extern "C" {
    fn py_callbacks() -> *mut Callbacks;
    fn py_gc_collect() -> c_int;
    fn py_closegenerators();
    fn py_newnil(out: ffi::py_OutRef);
    fn py_newlistn(out: ffi::py_OutRef, length: c_int);
    fn py_str(value: ffi::py_Ref) -> bool;
    fn py_repr(value: ffi::py_Ref) -> bool;
    fn py_bool(value: ffi::py_Ref) -> c_int;
    fn py_iter(value: ffi::py_Ref) -> bool;
    fn py_next(value: ffi::py_Ref) -> c_int;
    fn py_raise(value: ffi::py_Ref) -> bool;
    fn py_vectorcall(argc: u16, kwargc: u16) -> bool;
    fn py_totype(value: ffi::py_Ref) -> ffi::py_Type;
    fn py_tpname(value_type: ffi::py_Type) -> *const c_char;
    fn pk_import(name: *const c_char) -> c_int;
    fn pk_module_not_found(name: *const c_char) -> bool;
    fn pk_find_special(value: ffi::py_Ref, name: ffi::py_Name) -> c_int;
    fn py_issubclass(derived: ffi::py_Type, base: ffi::py_Type) -> bool;
    fn py_bindproperty(
        value_type: ffi::py_Type,
        name: *const c_char,
        getter: ffi::py_CFunction,
        setter: ffi::py_CFunction,
    );
    fn pk_held_type(value_type: ffi::py_Type) -> ffi::py_Type;
    fn pk_held_value(value: ffi::py_Ref) -> ffi::py_Ref;
    fn pk_can_claim_class(value: ffi::py_Ref) -> bool;
    fn pk_union_members(value: ffi::py_Ref) -> ffi::py_Ref;
    fn pk_formatexc(length: *mut c_int) -> *mut c_char;
    fn py_sys_settrace(function: Option<TraceFunction>, reset: bool);
}

/// The type that the instances of a class hold, see `Obj::held_value`.
pub fn held_type(class: ffi::py_Type) -> Option<ffi::py_Type> {
    // SAFETY: the type is live.
    let held = unsafe { pk_held_type(class) };
    (held != 0).then_some(held)
}

/// The report for the pending exception, as `CPython` prints it, without the
/// line break at the end. It may contain NUL characters.
pub fn pending_report() -> Option<Vec<u8>> {
    let mut length = 0;
    // SAFETY: the VM is active; the engine gives null or `length` bytes that
    // the caller owns. They are copied before they are released once.
    unsafe {
        let text = pk_formatexc(&raw mut length);
        if text.is_null() {
            return None;
        }
        let size = usize::try_from(length).unwrap_or_default();
        let report = std::slice::from_raw_parts(text.cast::<u8>(), size).to_vec();
        ffi::py_free(text.cast());
        Some(report)
    }
}

/// Marks that a Python exception is pending in the VM.
#[derive(Debug, Clone, Copy)]
pub struct Raised;

pub type PyResult<T> = Result<T, Raised>;

/// One Python value, held by copy.
#[derive(Clone, Copy)]
pub struct Obj(ffi::py_TValue);

/// A result under construction; `store` turns it into Python objects.
pub enum Py {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Vec<u8>),
    Bytes(Vec<u8>),
    Tuple(Vec<Self>),
    List(Vec<Self>),
    Obj(Obj),
}

impl From<&str> for Py {
    fn from(value: &str) -> Self {
        Self::Str(value.as_bytes().to_vec())
    }
}

impl From<String> for Py {
    fn from(value: String) -> Self {
        Self::Str(value.into_bytes())
    }
}

fn length(value: usize) -> PyResult<c_int> {
    c_int::try_from(value).map_err(|_| {
        raise(
            Error::Overflow,
            "a Python object cannot hold more than 2 GiB",
        )
    })
}

impl Py {
    /// Write this value to `out`, which must stay reachable for the VM.
    fn store(&self, out: ffi::py_Ref) -> PyResult<()> {
        // SAFETY: `out` is writable storage for one value that the VM can
        // reach, and no constructor below runs Python code or collects.
        unsafe {
            match self {
                Self::None => ffi::py_newnone(out),
                Self::Bool(value) => ffi::py_newbool(out, *value),
                Self::Int(value) => ffi::py_newint(out, *value),
                Self::Float(value) => ffi::py_newfloat(out, *value),
                Self::Str(value) => {
                    let target = ffi::py_newstrn(out, length(value.len())?);
                    ptr::copy_nonoverlapping(value.as_ptr(), target.cast(), value.len());
                }
                Self::Bytes(value) => {
                    let target = ffi::py_newbytes(out, length(value.len())?);
                    ptr::copy_nonoverlapping(value.as_ptr(), target, value.len());
                }
                Self::Tuple(items) => {
                    let count = length(items.len())?;
                    let data = ffi::py_newtuple(out, count);
                    for index in 0..items.len() {
                        py_newnil(data.add(index));
                    }
                    for (index, item) in items.iter().enumerate() {
                        item.store(data.add(index))?;
                    }
                }
                Self::List(items) => {
                    let count = length(items.len())?;
                    py_newlistn(out, count);
                    for index in 0..count {
                        ffi::py_newnone(ffi::py_list_getitem(out, index));
                    }
                    for (index, item) in (0..count).zip(items) {
                        item.store(ffi::py_list_getitem(out, index))?;
                    }
                }
                Self::Obj(value) => ptr::write(out, value.0),
            }
        }
        Ok(())
    }
}

/// Finish a native callback: store the result or report the exception.
pub fn finish(result: PyResult<Py>) -> bool {
    result
        .and_then(|value| {
            // SAFETY: the VM is active during a callback; the return register
            // is always writable and reachable.
            value.store(unsafe { ffi::py_retval() })
        })
        .is_ok()
}

/// Define a `PocketPy` callback around `fn(&Args) -> PyResult<Py>`.
macro_rules! callback {
    ($(#[$meta:meta])* $visibility:vis $name:ident, $body:expr) => {
        $(#[$meta])*
        $visibility unsafe extern "C" fn $name(
            argc: ::std::ffi::c_int,
            stack: ::kipferl_pocketpy_sys::py_StackRef,
        ) -> bool {
            // SAFETY: PocketPy supplies an active stack with `argc` values.
            let arguments = unsafe { $crate::modules::py_api::Args::new(argc, stack) };
            let body: fn(
                &$crate::modules::py_api::Args,
            ) -> $crate::modules::py_api::PyResult<$crate::modules::py_api::Py> = $body;
            $crate::modules::py_api::finish(body(&arguments))
        }
    };
}
pub(super) use callback;

/// The arguments of one native call, copied out of the VM stack.
pub struct Args {
    count: usize,
    values: ffi::py_StackRef,
}

impl Args {
    /// # Safety
    /// `values` must be the argument stack of the running callback and hold
    /// `count` initialized values.
    pub unsafe fn new(count: c_int, values: ffi::py_StackRef) -> Self {
        Self {
            count: usize::try_from(count).unwrap_or(0),
            values,
        }
    }

    pub const fn len(&self) -> usize {
        self.count
    }

    /// Argument `index`; a `TypeError` when the caller passed too few.
    pub fn get(&self, index: usize) -> PyResult<Obj> {
        self.optional(index)
            .ok_or_else(|| raise(Error::Type, "too few arguments"))
    }

    pub fn optional(&self, index: usize) -> Option<Obj> {
        // SAFETY: the bounds check keeps the read inside the callback's stack.
        (index < self.count).then(|| Obj(unsafe { *self.values.add(index) }))
    }

    /// Argument `index`, or `None` when it is absent or Python's `None`.
    pub fn some(&self, index: usize) -> Option<Obj> {
        self.optional(index).filter(|value| !value.is_none())
    }
}

/// The exception classes that native modules raise by themselves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Type,
    Value,
    Runtime,
    Overflow,
    Lookup,
    Eof,
    Memory,
    NotImplemented,
}

impl Error {
    const fn name(self) -> &'static CStr {
        match self {
            Self::Type => c"TypeError",
            Self::Value => c"ValueError",
            Self::Runtime => c"RuntimeError",
            Self::Overflow => c"OverflowError",
            Self::Lookup => c"LookupError",
            Self::Eof => c"EOFError",
            Self::Memory => c"MemoryError",
            Self::NotImplemented => c"NotImplementedError",
        }
    }
}

/// Raise a built-in exception with a message.
pub fn raise(error: Error, message: &str) -> Raised {
    raise_named(error.name(), &[Py::from(message)])
}

/// Raise the built-in class `name`, or `ValueError` when the engine lacks it.
pub fn raise_named(name: &'static CStr, arguments: &[Py]) -> Raised {
    let class = builtin(name).unwrap_or_else(|| {
        // SAFETY: type objects live as long as the VM.
        Obj(unsafe { *ffi::py_tpobject(predefined_type(ffi::py_PredefinedType_tp_ValueError)) })
    });
    match class.call(arguments) {
        Ok(exception) => raise_object(exception),
        Err(raised) => raised,
    }
}

pub fn raise_object(exception: Obj) -> Raised {
    // SAFETY: the value is initialized; `py_raise` copies it into the VM.
    unsafe { py_raise(exception.raw()) };
    Raised
}

pub fn type_error(message: &str) -> Raised {
    raise(Error::Type, message)
}

pub fn value_error(message: &str) -> Raised {
    raise(Error::Value, message)
}

/// Look up a name in `builtins`.
pub fn builtin(name: &'static CStr) -> Option<Obj> {
    module(c"builtins").and_then(|builtins| builtins.dict_attribute(name))
}

/// A module that is already loaded.
pub fn module(name: &CStr) -> Option<Obj> {
    // SAFETY: the VM is active and `name` is NUL-terminated.
    let raw = unsafe { ffi::py_getmodule(name.as_ptr()) };
    // SAFETY: a non-null module reference points to an initialized value.
    (!raw.is_null()).then(|| Obj(unsafe { *raw }))
}

/// Import what an `import` statement of the program gets, which is not always
/// a module: the program can put any object into `sys.modules`.
pub fn import_for_program(name: &CStr) -> PyResult<Obj> {
    // A leading dot would mean a name in the package of the caller.
    let found = if name.to_bytes().starts_with(b".") {
        0
    } else {
        // SAFETY: the VM is active and `name` is NUL-terminated.
        unsafe { pk_import(name.as_ptr()) }
    };
    match found {
        1 => returned(true),
        0 => {
            // SAFETY: as above.
            unsafe { pk_module_not_found(name.as_ptr()) };
            Err(Raised)
        }
        _ => Err(Raised),
    }
}

/// Import a built-in module for native code, which loads it on first use. It
/// is the real one, whatever the program put into `sys.modules`.
pub fn import(name: &CStr) -> PyResult<Obj> {
    // SAFETY: the VM is active and `name` is NUL-terminated.
    match unsafe { ffi::py_import(name.as_ptr()) } {
        1 => returned(true),
        0 => Err(raise(
            Error::Runtime,
            &format!("module {name:?} is missing from this build"),
        )),
        _ => Err(Raised),
    }
}

/// Run a full garbage collection, which finalizes unreachable files.
pub fn collect() {
    // SAFETY: every live value of the caller is rooted by its callback stack.
    unsafe { py_gc_collect() };
}

/// Run the `finally` and `with` blocks of generators that are still suspended,
/// as `CPython` does at the end of a program. Without such generators this
/// compares two lengths.
pub fn close_generators() {
    // SAFETY: the VM is active, the program has ended and no callback runs.
    unsafe { py_closegenerators() };
}

pub fn set_trace(function: Option<TraceFunction>, reset: bool) {
    // SAFETY: the VM is active. Without `reset` this stores one pointer, so a
    // signal handler may do it as well.
    unsafe { py_sys_settrace(function, reset) };
}

/// Route the engine's own console traffic through native functions.
pub fn set_console(
    print: unsafe extern "C" fn(*const c_char),
    flush: unsafe extern "C" fn(),
    getchr: unsafe extern "C" fn() -> c_int,
) {
    // SAFETY: the VM is active and returns its own mutable callback table.
    let callbacks = unsafe { &mut *py_callbacks() };
    callbacks.print = Some(print);
    callbacks.flush = Some(flush);
    callbacks.getchr = Some(getchr);
}

impl Obj {
    pub const fn raw(&self) -> ffi::py_Ref {
        (&raw const self.0).cast_mut()
    }

    /// The engine's own reference to this module or class. Types, functions and
    /// frames keep the pointer they are given, so a copy would dangle.
    fn permanent(&self) -> ffi::py_Ref {
        if let Some(value_type) = self.as_type() {
            // SAFETY: the type is live and its object never moves.
            return unsafe { ffi::py_tpobject(value_type) };
        }
        self.dict_attribute(c"__name__")
            .and_then(|name| CString::new(name.str_bytes()?).ok())
            // SAFETY: the VM is active and the name is NUL-terminated.
            .map(|name| unsafe { ffi::py_getmodule(name.as_ptr()) })
            .filter(|reference| !reference.is_null())
            .unwrap_or_else(|| self.raw())
    }

    /// # Safety
    /// `source` must point to an initialized value.
    pub const unsafe fn read(source: ffi::py_Ref) -> Self {
        // SAFETY: upheld by the caller.
        Self(unsafe { *source })
    }

    /// # Safety
    /// `target` must be writable storage for one value.
    pub const unsafe fn write(self, target: ffi::py_Ref) {
        // SAFETY: upheld by the caller.
        unsafe { ptr::write(target, self.0) };
    }

    pub const fn value(&self) -> Value {
        // SAFETY: `self` holds one initialized value for the borrow's lifetime.
        unsafe { Value::from_raw(self.raw()) }
    }

    pub const fn to_py(self) -> Py {
        Py::Obj(self)
    }

    pub fn is(&self, value_type: ffi::py_PredefinedType) -> bool {
        self.value().is_type(value_type)
    }

    pub fn is_none(&self) -> bool {
        self.is(ffi::py_PredefinedType_tp_NoneType)
    }

    pub fn is_str(&self) -> bool {
        self.is(ffi::py_PredefinedType_tp_str)
    }

    pub fn is_bytes(&self) -> bool {
        self.is(ffi::py_PredefinedType_tp_bytes)
    }

    pub fn type_id(&self) -> ffi::py_Type {
        self.value().value_type()
    }

    pub fn is_instance(&self, value_type: ffi::py_Type) -> bool {
        self.value().is_instance(value_type)
    }

    /// The type this class object stands for.
    pub fn as_type(&self) -> Option<ffi::py_Type> {
        self.is(ffi::py_PredefinedType_tp_type)
            // SAFETY: the check above establishes a type object.
            .then(|| unsafe { py_totype(self.raw()) })
    }

    pub fn type_name(&self) -> String {
        type_name(self.type_id())
    }

    /// UTF-8 bytes of a string. Lone surrogates keep their three-byte form.
    pub fn str_bytes(&self) -> Option<Vec<u8>> {
        if !self.is_str() {
            return None;
        }
        let mut size = 0;
        // SAFETY: the check above establishes a string.
        let data = unsafe { ffi::py_tostrn(self.raw(), &raw mut size) };
        Some(copy(data.cast(), size))
    }

    pub fn string(&self) -> Option<String> {
        self.str_bytes()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        self.value().bytes()
    }

    /// The content of any bytes-like object the engine knows.
    pub fn bytes_like(&self) -> PyResult<Vec<u8>> {
        if let Some(bytes) = self.bytes() {
            return Ok(bytes);
        }
        if let Some(bytes) = super::bytearray::view(self) {
            return Ok(bytes.to_vec());
        }
        // An array gives its memory, so an item can be more than one byte.
        if self.type_name() == "array"
            && let Some(convert) = self.lookup(c"tobytes")?
        {
            return convert
                .call(&[])?
                .bytes()
                .ok_or_else(|| type_error("tobytes() returned non-bytes"));
        }
        Err(type_error(&format!(
            "a bytes-like object is required, not '{}'",
            self.type_name()
        )))
    }

    /// An `int`, `bool` or object with `__index__`.
    pub fn index(&self) -> PyResult<i64> {
        if let Some(value) = self.value().integer() {
            return Ok(value);
        }
        if let Some(value) = self.value().boolean() {
            return Ok(i64::from(value));
        }
        if let Some(result) = self.special(c"__index__", &[])? {
            let value = result.value();
            return value
                .integer()
                .or_else(|| value.boolean().map(i64::from))
                .ok_or_else(|| {
                    type_error(&format!(
                        "__index__ returned non-int (type {})",
                        result.type_name()
                    ))
                });
        }
        Err(type_error(&format!(
            "'{}' object cannot be interpreted as an integer",
            self.type_name()
        )))
    }

    pub fn float(&self) -> PyResult<f64> {
        self.value().cast_number().map_err(|()| Raised)
    }

    pub fn truthy(&self) -> PyResult<bool> {
        // SAFETY: the value is initialized; a negative result means an
        // exception from a user-defined `__bool__`.
        match unsafe { py_bool(self.raw()) } {
            result if result < 0 => Err(Raised),
            result => Ok(result != 0),
        }
    }

    pub fn str(&self) -> PyResult<Self> {
        // SAFETY: the value is initialized; success fills the return register.
        returned(unsafe { py_str(self.raw()) })
    }

    pub fn repr(&self) -> PyResult<Self> {
        // SAFETY: the value is initialized; success fills the return register.
        returned(unsafe { py_repr(self.raw()) })
    }

    /// Items of a tuple or list.
    pub fn sequence(&self) -> Option<Vec<Self>> {
        let list = self.is(ffi::py_PredefinedType_tp_list);
        if !list && !self.is(ffi::py_PredefinedType_tp_tuple) {
            return None;
        }
        // SAFETY: the checks above establish a list or tuple, every index is
        // below its length, and nothing here can change the container.
        Some(unsafe {
            if list {
                (0..ffi::py_list_len(self.raw()))
                    .map(|index| Self(*ffi::py_list_getitem(self.raw(), index)))
                    .collect()
            } else {
                (0..ffi::py_tuple_len(self.raw()))
                    .map(|index| Self(*ffi::py_tuple_getitem(self.raw(), index)))
                    .collect()
            }
        })
    }

    /// Item `index` of a tuple or list, or `None` past its end.
    pub fn item(&self, index: usize) -> Option<Self> {
        let index = c_int::try_from(index).ok()?;
        // SAFETY: the checks establish a list or tuple, and the index is below
        // its current length.
        unsafe {
            if self.is(ffi::py_PredefinedType_tp_list) {
                (index < ffi::py_list_len(self.raw()))
                    .then(|| Self(*ffi::py_list_getitem(self.raw(), index)))
            } else if self.is(ffi::py_PredefinedType_tp_tuple) {
                (index < ffi::py_tuple_len(self.raw()))
                    .then(|| Self(*ffi::py_tuple_getitem(self.raw(), index)))
            } else {
                None
            }
        }
    }

    /// Convert every item of a tuple or list with code that may run Python.
    ///
    /// Such code can change a list and collect what it held, so each item is
    /// read when its turn comes and kept alive meanwhile.
    pub fn map_items<T>(
        &self,
        mut each: impl FnMut(Self) -> PyResult<T>,
    ) -> Option<PyResult<Vec<T>>> {
        if !self.is(ffi::py_PredefinedType_tp_list) && !self.is(ffi::py_PredefinedType_tp_tuple) {
            return None;
        }
        let mut results = Vec::new();
        loop {
            let Some(item) = self.item(results.len()) else {
                return Some(Ok(results));
            };
            let item = Kept::new(item);
            match each(item.get()) {
                Ok(result) => results.push(result),
                Err(raised) => return Some(Err(raised)),
            }
        }
    }

    /// Call `each` for every item of any iterable.
    pub fn for_each(&self, mut each: impl FnMut(Self) -> PyResult<()>) -> PyResult<()> {
        // SAFETY: the value is initialized; success fills the return register.
        let iterator = Kept::new(returned(unsafe { py_iter(self.raw()) })?);
        loop {
            let Some(item) = iterator.get().next()? else {
                return Ok(());
            };
            let item = Kept::new(item);
            each(item.get())?;
        }
    }

    /// The next item of an iterator, or `None` at its end.
    pub fn next(&self) -> PyResult<Option<Self>> {
        // SAFETY: the caller keeps the iterator alive while Python code runs.
        match unsafe { py_next(self.raw()) } {
            0 => Ok(None),
            1 => returned(true).map(Some),
            _ => Err(Raised),
        }
    }

    pub fn attribute(&self, name: &CStr) -> PyResult<Self> {
        // SAFETY: the value is initialized and the name is NUL-terminated.
        returned(unsafe { ffi::py_getattr(self.raw(), ffi::py_name(name.as_ptr())) })
    }

    /// An attribute that may be missing; other errors stay pending.
    pub fn lookup(&self, name: &CStr) -> PyResult<Option<Self>> {
        attempt(
            predefined_type(ffi::py_PredefinedType_tp_AttributeError),
            || self.attribute(name),
        )
    }

    /// The number, text or tuple inside a member of `IntEnum` or `StrEnum` or
    /// a named tuple, which cannot extend these types themselves.
    pub fn held_value(&self) -> Option<Self> {
        // SAFETY: the value is initialized; a non-null reference points to one.
        unsafe {
            let held = pk_held_value(self.raw());
            (!held.is_null()).then(|| Self(*held))
        }
    }

    /// Whether a lookup of `__class__` could name another class than the type.
    pub fn can_claim_class(&self) -> bool {
        // SAFETY: the value is initialized.
        unsafe { pk_can_claim_class(self.raw()) }
    }

    /// The members of a union such as `int | str`, a tuple.
    pub fn union_members(&self) -> Option<Self> {
        // SAFETY: the value is initialized; a non-null reference points to one.
        unsafe {
            let members = pk_union_members(self.raw());
            (!members.is_null()).then(|| Self(*members))
        }
    }

    /// Whether the value has an attribute dictionary. Numbers, strings and
    /// containers have none.
    pub fn has_dict(&self) -> bool {
        // SAFETY: the value is initialized.
        unsafe { ffi::py_hasdict(self.raw()) }
    }

    /// Read the object's own dictionary without calling any hooks. An object
    /// without a dictionary has no such attribute.
    pub fn dict_attribute(&self, name: &CStr) -> Option<Self> {
        if !self.has_dict() {
            return None;
        }
        // SAFETY: the object has a dictionary and the name is NUL-terminated.
        let raw = unsafe { ffi::py_getdict(self.raw(), ffi::py_name(name.as_ptr())) };
        // SAFETY: a non-null item reference points to an initialized value.
        (!raw.is_null()).then(|| Self(unsafe { *raw }))
    }

    /// Write the object's own dictionary without calling any hooks. An object
    /// without a dictionary raises `AttributeError`.
    pub fn set_dict(&self, name: &CStr, value: &Py) -> PyResult<()> {
        if !self.has_dict() {
            let message = format!(
                "'{}' object has no attribute '{}'",
                self.type_name(),
                name.to_string_lossy()
            );
            return Err(raise_named(c"AttributeError", &[Py::from(message)]));
        }
        let kept = Kept::build(value)?;
        // SAFETY: the object has a dictionary, and both values are initialized.
        unsafe { ffi::py_setdict(self.raw(), ffi::py_name(name.as_ptr()), kept.get().raw()) };
        Ok(())
    }

    pub fn call(&self, arguments: &[Py]) -> PyResult<Self> {
        let count = u16::try_from(arguments.len()).map_err(|_| type_error("too many arguments"))?;
        push(&self.to_py())?;
        // SAFETY: the VM stack is active. The nil slot marks a call without a
        // bound receiver, as `py_vectorcall` requires.
        unsafe { py_newnil(ffi::py_pushtmp()) };
        for argument in arguments {
            push(argument)?;
        }
        // SAFETY: the callable, nil and `count` arguments are on the stack;
        // the call removes all of them.
        returned(unsafe { py_vectorcall(count, 0) })
    }

    pub fn call_method(&self, name: &CStr, arguments: &[Py]) -> PyResult<Self> {
        self.attribute(name)?.call(arguments)
    }

    /// Call a special method the way an operator does: the class has it, and
    /// an attribute of the object with the same name does not count.
    pub fn special(&self, name: &CStr, arguments: &[Self]) -> PyResult<Option<Self>> {
        // SAFETY: the VM is active, the value is initialized, and the name is
        // NUL-terminated.
        let found = unsafe { pk_find_special(self.raw(), ffi::py_name(name.as_ptr())) };
        if found == 0 {
            return Ok(None);
        }
        let method = Kept::new(returned(found > 0)?);
        let given: Vec<Py> = arguments.iter().map(|argument| argument.to_py()).collect();
        method.get().call(&given).map(Some)
    }

    /// Native state stored in this object.
    ///
    /// # Safety
    /// The object must have been created with `T` as its userdata.
    pub unsafe fn state<'a, T>(&self) -> &'a T {
        // SAFETY: upheld by the caller; PocketPy keeps userdata at a fixed
        // address until the object is collected, which cannot happen while a
        // callback still holds the object on its stack.
        unsafe { &*ffi::py_touserdata(self.raw()).cast::<T>() }
    }
}

fn push(value: &Py) -> PyResult<()> {
    // SAFETY: the VM is active; the new slot is initialized before anything
    // else can observe it.
    let slot = unsafe {
        let slot = ffi::py_pushtmp();
        py_newnil(slot);
        slot
    };
    value.store(slot)
}

fn copy(data: *const u8, size: c_int) -> Vec<u8> {
    let size = usize::try_from(size).unwrap_or(0);
    if size == 0 || data.is_null() {
        return Vec::new();
    }
    // SAFETY: the engine returned `size` initialized bytes at `data`, which
    // stay valid until the next allocation; the copy happens before that.
    unsafe { slice::from_raw_parts(data, size) }.to_vec()
}

fn returned(success: bool) -> PyResult<Obj> {
    if success {
        // SAFETY: a successful operation initialized the return register.
        Ok(Obj(unsafe { *ffi::py_retval() }))
    } else {
        Err(Raised)
    }
}

/// Run `operation` and turn an exception of type `error` into `None`.
///
/// This also removes whatever the failed operation left on the VM stack, so
/// that enclosing `Kept` roots stay valid.
pub fn attempt<T>(
    error: ffi::py_Type,
    operation: impl FnOnce() -> PyResult<T>,
) -> PyResult<Option<T>> {
    // SAFETY: the VM is active; this is the current top of its stack.
    let top = unsafe { ffi::py_peek(0) };
    match operation() {
        Ok(value) => Ok(Some(value)),
        // SAFETY: an exception is pending, and `top` still lies inside the
        // stack because the operation only pushed values above it.
        Err(raised) => unsafe {
            if ffi::py_matchexc(error) {
                ffi::py_clearexc(top);
                Ok(None)
            } else {
                Err(raised)
            }
        },
    }
}

pub fn type_name(value_type: ffi::py_Type) -> String {
    // SAFETY: the type is live and its name is a NUL-terminated string.
    unsafe { CStr::from_ptr(py_tpname(value_type)) }
        .to_string_lossy()
        .into_owned()
}

pub fn is_subclass(derived: ffi::py_Type, base: ffi::py_Type) -> bool {
    // SAFETY: both identify live types of the active VM.
    unsafe { py_issubclass(derived, base) }
}

/// A value kept alive on the VM stack while Python code runs.
///
/// Drop order must be the reverse of creation, which lexical scopes give.
pub struct Kept(ffi::py_Ref);

impl Kept {
    pub fn new(value: Obj) -> Self {
        // SAFETY: the VM is active; the slot is written before it is visible.
        unsafe {
            let slot = ffi::py_pushtmp();
            ptr::write(slot, value.0);
            Self(slot)
        }
    }

    pub fn build(value: &Py) -> PyResult<Self> {
        // SAFETY: the VM is active; nil is a valid value for the collector.
        let kept = unsafe {
            let slot = ffi::py_pushtmp();
            py_newnil(slot);
            Self(slot)
        };
        value.store(kept.0)?;
        Ok(kept)
    }

    pub const fn get(&self) -> Obj {
        // SAFETY: the VM stack is one fixed allocation, so the slot stays
        // valid and initialized until this guard pops it.
        Obj(unsafe { *self.0 })
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        // SAFETY: guards are dropped in reverse order of creation, so this
        // guard's slot is the top of the stack.
        unsafe { ffi::py_pop() };
    }
}

/// Create a native class in `module` and return its type.
pub fn new_type(
    module: Obj,
    name: &'static CStr,
    base: ffi::py_Type,
    destructor: ffi::py_Dtor,
) -> ffi::py_Type {
    // SAFETY: `module` is a live module, `name` is static, and the destructor
    // follows the userdata contract of `new_object`.
    unsafe { ffi::py_newtype(name.as_ptr(), base, module.permanent(), destructor) }
}

pub fn type_object(value_type: ffi::py_Type) -> Obj {
    // SAFETY: type objects live as long as the VM.
    Obj(unsafe { *ffi::py_tpobject(value_type) })
}

pub const fn object_type() -> ffi::py_Type {
    // `tp_object` is the first predefined type.
    1
}

pub fn method(value_type: ffi::py_Type, name: &'static CStr, callback: Callback) {
    // SAFETY: the type is live, the name static, and the callback uses the
    // engine's ABI.
    unsafe { ffi::py_bindmethod(value_type, name.as_ptr(), Some(callback)) };
}

pub fn property(value_type: ffi::py_Type, name: &'static CStr, getter: Callback) {
    // SAFETY: the type is live, the name static, and the callback uses the
    // engine's ABI.
    unsafe { py_bindproperty(value_type, name.as_ptr(), Some(getter), None) };
}

pub fn property_with_setter(
    value_type: ffi::py_Type,
    name: &'static CStr,
    getter: Callback,
    setter: Callback,
) {
    // SAFETY: the type is live, the name static, and the callbacks use the
    // engine's ABI.
    unsafe { py_bindproperty(value_type, name.as_ptr(), Some(getter), Some(setter)) };
}

/// Bind `signature` such as `f(a, b=None)` to a module or type object.
pub fn bind(target: Obj, signature: &'static CStr, callback: Callback) {
    // SAFETY: the target is live, the signature static, and the callback uses
    // the engine's ABI.
    unsafe { ffi::py_bind(target.permanent(), signature.as_ptr(), Some(callback)) };
}

/// Create an instance of `value_type` with a `__dict__` and boxed state.
///
/// The type's destructor must be `drop_state::<T>`.
pub fn new_object<T>(value_type: ffi::py_Type, state: T) -> Obj {
    let size = c_int::try_from(size_of::<T>()).unwrap_or(c_int::MAX);
    const { assert!(align_of::<T>() <= 8, "PocketPy aligns userdata to 8 bytes") };
    // SAFETY: the return register is writable; PocketPy reserves `size` bytes
    // of 8-byte aligned userdata, which `write` initializes before use.
    unsafe {
        let userdata = ffi::py_newobject(ffi::py_retval(), value_type, -1, size);
        ptr::write(userdata.cast::<T>(), state);
        Obj(*ffi::py_retval())
    }
}

/// Destructor for objects made by `new_object::<T>`.
pub unsafe extern "C" fn drop_state<T>(userdata: *mut c_void) {
    if !userdata.is_null() {
        // SAFETY: PocketPy calls the destructor once per object, whose
        // userdata was initialized as `T`.
        unsafe { ptr::drop_in_place(userdata.cast::<T>()) };
    }
}

/// Create an empty module object with the given name.
pub fn new_module(name: &'static CStr) -> Obj {
    // SAFETY: the VM is active and the name is static.
    Obj(unsafe { *ffi::py_newmodule(name.as_ptr()) })
}

/// Run embedded Python source in `module`, with `file` shown in tracebacks.
pub fn run_source(module: Obj, file: &'static CStr, source: &str) {
    let loaded = CString::new(source).is_ok_and(|source| {
        // SAFETY: the module is live and both strings outlive the call.
        unsafe {
            ffi::py_exec(
                source.as_ptr(),
                file.as_ptr(),
                ffi::py_CompileMode_EXEC_MODE,
                module.permanent(),
            )
        }
    });
    if !loaded {
        panic_embedded_failure(file);
    }
}

/// Run a build-time precompiled stdlib asset in `module` without embedding its
/// raw Python text in `.rodata`.
#[cfg(kipferl_precompiled_stdlib)]
#[expect(
    clippy::panic,
    reason = "The bytecode asset is part of this binary, so a failure is a build defect and not an input error."
)]
pub fn run_precompiled_asset(module: Obj, file: &'static CStr, asset_key: &str) {
    // SAFETY: `module.permanent()` is live in the active VM and `file` is static.
    let Some(loaded) = (unsafe {
        crate::precompiled::exec_precompiled_asset(asset_key, file, module.permanent())
    }) else {
        panic!("missing precompiled bytecode asset {asset_key} for {file:?}");
    };
    if !loaded {
        panic_embedded_failure(file);
    }
}

#[expect(
    clippy::panic,
    reason = "The source is part of this binary, so a failure is a build defect and not an input error."
)]
fn panic_embedded_failure(file: &'static CStr) -> ! {
    let description = pending_report().unwrap_or_default();
    eprintln!("{}", String::from_utf8_lossy(&description));
    panic!("embedded module source {file:?} failed");
}

#[cfg(kipferl_precompiled_stdlib)]
macro_rules! run_python_asset {
    ($module:expr, $file:expr, $path:literal) => {
        $crate::modules::py_api::run_precompiled_asset($module, $file, $path)
    };
}

#[cfg(not(kipferl_precompiled_stdlib))]
macro_rules! run_python_asset {
    ($module:expr, $file:expr, $path:literal) => {
        $crate::modules::py_api::run_source($module, $file, include_str!($path))
    };
}

pub(super) use run_python_asset;

#[cfg(kipferl_precompiled_stdlib)]
macro_rules! run_inline_asset {
    ($module:expr, $file:expr, $asset_key:literal, $source:ident) => {
        $crate::modules::py_api::run_precompiled_asset($module, $file, $asset_key)
    };
}

#[cfg(not(kipferl_precompiled_stdlib))]
macro_rules! run_inline_asset {
    ($module:expr, $file:expr, $asset_key:literal, $source:ident) => {
        $crate::modules::py_api::run_source($module, $file, $source)
    };
}

pub(super) use run_inline_asset;

#[cfg(test)]
mod tests {
    use super::{Kept, Py, attempt, builtin, module, predefined_type};
    use crate::Vm;
    use kipferl_pocketpy_sys as ffi;
    use std::process::Command;

    const TEST: &str = "modules::py_api::tests::values_without_a_dictionary_have_no_own_attributes";
    const CHILD: &str = "KIPFERL_TEST_OWN_VM";

    /// The VM starts once per process, and another unit test already does that.
    /// This test therefore runs itself again in a process of its own.
    #[test]
    fn values_without_a_dictionary_have_no_own_attributes() {
        if std::env::var_os(CHILD).is_some() {
            check_dictionaries();
            return;
        }
        let output = std::env::current_exe().and_then(|program| {
            Command::new(program)
                .args(["--exact", TEST])
                .env(CHILD, "1")
                .output()
        });
        let Ok(output) = output else {
            panic!("the test program starts again: {output:?}");
        };
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{report}");
        assert!(report.contains("1 passed"), "{report}");
    }

    fn check_dictionaries() {
        let vm = Vm::initialize();
        assert!(vm.is_ok(), "this process starts no other VM");

        for value in [
            Py::None,
            Py::Bool(true),
            Py::Int(5),
            Py::from("text"),
            Py::List(vec![Py::Int(1)]),
            Py::Tuple(vec![Py::Int(1)]),
        ] {
            let Ok(kept) = Kept::build(&value) else {
                panic!("a simple value can be built");
            };
            let object = kept.get();
            assert!(object.dict_attribute(c"name").is_none());
            let type_name = object.type_name();
            let error = predefined_type(ffi::py_PredefinedType_tp_AttributeError);
            // `attempt` returns `None` only for the expected exception.
            let stored = attempt(error, || object.set_dict(c"name", &Py::Int(1)));
            assert!(matches!(stored, Ok(None)), "{type_name} accepted a name");
        }

        // A module, a class and an instance have dictionaries.
        let class = builtin(c"ValueError");
        let instance = class.and_then(|class| class.call(&[]).ok());
        for object in [module(c"builtins"), class, instance] {
            let Some(object) = object else {
                panic!("the engine defines this object");
            };
            assert!(object.set_dict(c"_kipferl_test", &Py::Int(1)).is_ok());
            assert!(object.dict_attribute(c"_kipferl_test").is_some());
        }
    }
}
