//! Direct access to the engine's lists, dictionaries and strings, for modules
//! that walk or build large structures.

use std::ffi::{c_char, c_int, c_void};
use std::slice;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{Error, Kept, Obj, Py, PyResult, Raised, attempt, raise};
use crate::native::predefined_type;

unsafe extern "C" {
    fn py_applydict(
        object: ffi::py_Ref,
        visit: unsafe extern "C" fn(ffi::py_Name, ffi::py_Ref, *mut c_void) -> bool,
        context: *mut c_void,
    ) -> bool;
    fn py_name2ref(name: ffi::py_Name) -> ffi::py_Ref;
    fn py_namev(text: TextView) -> ffi::py_Name;
}

/// Build one value on the VM stack. It is not reachable afterwards: store it
/// somewhere before Python code runs again.
fn build(store: impl FnOnce(ffi::py_OutRef)) -> Obj {
    // SAFETY: the VM is active, `store` initializes the slot, and nothing runs
    // between the two stack operations that could collect or move the value.
    unsafe {
        let slot = ffi::py_pushtmp();
        store(slot);
        let value = Obj::read(slot);
        ffi::py_pop();
        value
    }
}

pub fn new_text(bytes: Vec<u8>) -> PyResult<Obj> {
    Ok(Kept::build(&Py::Str(bytes))?.get())
}

pub fn new_list() -> Obj {
    // SAFETY: the slot is writable storage.
    build(|slot| unsafe { ffi::py_newlist(slot) })
}

pub fn new_dict() -> Obj {
    // SAFETY: the slot is writable storage.
    build(|slot| unsafe { ffi::py_newdict(slot) })
}

pub fn none() -> Obj {
    // SAFETY: the slot is writable storage.
    build(|slot| unsafe { ffi::py_newnone(slot) })
}

pub fn boolean(value: bool) -> Obj {
    // SAFETY: the slot is writable storage.
    build(|slot| unsafe { ffi::py_newbool(slot, value) })
}

pub fn integer(value: i64) -> Obj {
    // SAFETY: the slot is writable storage.
    build(|slot| unsafe { ffi::py_newint(slot, value) })
}

pub fn float(value: f64) -> Obj {
    // SAFETY: the slot is writable storage.
    build(|slot| unsafe { ffi::py_newfloat(slot, value) })
}

/// Values kept alive in one list, for structures of any depth. The VM stack
/// has a fixed size, so one `Kept` per level could overflow it.
pub struct Roots(Kept);

impl Roots {
    pub fn new() -> Self {
        Self(Kept::new(new_list()))
    }

    pub fn len(&self) -> c_int {
        // SAFETY: the kept value is a list.
        unsafe { ffi::py_list_len(self.0.get().raw()) }
    }

    pub fn push(&self, value: &Obj) {
        append(&self.0.get(), value);
    }

    /// The list that holds the values.
    pub const fn list(&self) -> Obj {
        self.0.get()
    }

    pub fn get(&self, index: c_int) -> Option<Obj> {
        self.0.get().item(usize::try_from(index).ok()?)
    }

    /// Release every value after the first `length`.
    pub fn truncate(&self, length: c_int) {
        let list = self.0.get();
        for index in (length..self.len()).rev() {
            // SAFETY: the index is below the length of the list.
            unsafe { ffi::py_list_delitem(list.raw(), index) };
        }
    }
}

/// Append to `list`, which must be a list.
pub fn append(list: &Obj, value: &Obj) {
    debug_assert!(list.is(ffi::py_PredefinedType_tp_list));
    // SAFETY: the caller passes a live list, and the engine copies the value.
    unsafe { ffi::py_list_append(list.raw(), value.raw()) };
}

/// Set an item of `dict`, which must be a dictionary.
pub fn insert(dict: &Obj, key: &Obj, value: &Obj) -> PyResult<()> {
    debug_assert!(dict.is_instance(predefined_type(ffi::py_PredefinedType_tp_dict)));
    // SAFETY: the caller passes a live dictionary; key and value are live.
    if unsafe { ffi::py_dict_setitem(dict.raw(), key.raw(), value.raw()) } {
        Ok(())
    } else {
        Err(Raised)
    }
}

/// The entries of a dictionary in insertion order.
pub fn entries(dict: &Obj) -> PyResult<Vec<(Obj, Obj)>> {
    unsafe extern "C" fn collect(key: ffi::py_Ref, value: ffi::py_Ref, out: *mut c_void) -> bool {
        // SAFETY: `out` is the vector below, and both references point to
        // initialized values for the duration of this call.
        unsafe {
            (*out.cast::<Vec<(Obj, Obj)>>()).push((Obj::read(key), Obj::read(value)));
        }
        true
    }
    let mut found: Vec<(Obj, Obj)> = Vec::new();
    // SAFETY: the callback only copies values and cannot change the dictionary.
    if unsafe { ffi::py_dict_apply(dict.raw(), Some(collect), (&raw mut found).cast()) } {
        Ok(found)
    } else {
        Err(Raised)
    }
}

/// The names of an object, which `vars()` gives and which are a dict in `CPython`.
#[derive(Clone, Copy)]
pub struct Names(Obj);

impl Names {
    pub fn read(value: Obj) -> Option<Self> {
        value
            .is(ffi::py_PredefinedType_tp_namedict)
            .then_some(Self(value))
    }

    /// The object that has the names.
    pub fn owner(self) -> Obj {
        // SAFETY: the first slot of this type holds the object.
        unsafe { Obj::read(ffi::py_getslot(self.0.raw(), 0)) }
    }

    /// The names with their values, in the order of a dict.
    pub fn entries(self) -> Vec<(Obj, Obj)> {
        unsafe extern "C" fn collect(
            name: ffi::py_Name,
            value: ffi::py_Ref,
            out: *mut c_void,
        ) -> bool {
            // SAFETY: `out` is the vector below. A name has a text that lives as
            // long as the program, and the value is initialized.
            unsafe {
                let name = Obj::read(py_name2ref(name));
                (*out.cast::<Vec<(Obj, Obj)>>()).push((name, Obj::read(value)));
            }
            true
        }
        let mut found: Vec<(Obj, Obj)> = Vec::new();
        // SAFETY: the owner has names, and the callback only copies values.
        unsafe { py_applydict(self.owner().raw(), collect, (&raw mut found).cast()) };
        found
    }

    /// The value of a name in a loop over the names. A hook may have removed it
    /// since the loop started, which is an error as with a dict.
    pub fn value(self, name: Obj) -> PyResult<Obj> {
        let mut size: c_int = 0;
        // SAFETY: the name is a string and the owner has names. The engine keeps
        // the name for the rest of the program, which it did already.
        let found = unsafe {
            let data = ffi::py_tostrn(name.raw(), &raw mut size);
            ffi::py_getdict(self.owner().raw(), py_namev(TextView { data, size }))
        };
        if found.is_null() {
            return Err(raise(
                Error::Runtime,
                "dictionary changed size during iteration",
            ));
        }
        // SAFETY: a name that was found has an initialized value.
        Ok(unsafe { Obj::read(found) })
    }

    /// Check at the end of a loop that there are still `length` names.
    pub fn check_length(self, length: usize) -> PyResult<()> {
        if self.entries().len() == length {
            return Ok(());
        }
        Err(raise(
            Error::Runtime,
            "dictionary changed size during iteration",
        ))
    }
}

/// The text of a name for the engine.
#[repr(C)]
struct TextView {
    data: *const c_char,
    size: c_int,
}

/// Call `read` with the text of `value`, which must be a string.
pub fn with_text<T>(value: &Obj, read: impl FnOnce(&[u8]) -> T) -> T {
    let mut size: c_int = 0;
    // SAFETY: the caller passes a live string; the engine returns its data.
    let data = unsafe { ffi::py_tostrn(value.raw(), &raw mut size) };
    let length = usize::try_from(size).unwrap_or(0);
    if data.is_null() || length == 0 {
        return read(&[]);
    }
    // SAFETY: `value` is borrowed for the whole call, so its data stays put.
    read(unsafe { slice::from_raw_parts(data.cast(), length) })
}

/// Identity of a heap object, as `id()` reports it.
pub fn address(value: &Obj) -> usize {
    // SAFETY: a value whose `is_ptr` is set holds an object pointer.
    unsafe {
        let raw = &*value.raw();
        if raw.is_ptr {
            raw.__bindgen_anon_1._obj.addr()
        } else {
            0
        }
    }
}

/// Run `operation` and hand back any exception it raises. The exception is not
/// reachable: keep it before Python code runs again.
pub fn catch<T>(operation: impl FnOnce() -> PyResult<T>) -> PyResult<Result<T, Obj>> {
    let base = predefined_type(ffi::py_PredefinedType_tp_BaseException);
    Ok(attempt(base, operation)?.ok_or_else(|| {
        // SAFETY: a matched exception was stored in the return register.
        unsafe { Obj::read(ffi::py_retval()) }
    }))
}
