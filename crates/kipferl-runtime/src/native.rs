use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::mem;
use std::ptr;
use std::slice;
use std::sync::OnceLock;

use kipferl_pocketpy_sys as ffi;

#[repr(C)]
struct NativePyCallbacks {
    importfile: Option<unsafe extern "C" fn(*const c_char, *mut c_int) -> *mut c_char>,
    lazyimport: Option<unsafe extern "C" fn(*const c_char) -> ffi::py_GlobalRef>,
}

unsafe extern "C" {
    #[allow(
        clashing_extern_declarations,
        reason = "Matches PocketPy's py_Callbacks C struct prefix to install the lazyimport callback"
    )]
    fn py_callbacks() -> *mut NativePyCallbacks;
    fn py_newpackage(path: *const c_char) -> ffi::py_GlobalRef;
    fn py_alias_module(alias: *const c_char, target: ffi::py_GlobalRef);
    fn py_load_builtin_module(name: *const c_char) -> ffi::py_GlobalRef;
    fn py_checkexc() -> bool;
}

static REGISTERED_MODULES: OnceLock<&'static [NativeModule]> = OnceLock::new();

/// Convert an identifier from the vendored predefined-type enum to its ABI type.
#[expect(
    clippy::expect_used,
    reason = "Internal callers pass vendored predefined IDs (0..=65), which fit the signed 16-bit ABI; check future ABI changes rather than truncate"
)]
pub fn predefined_type(value: ffi::py_PredefinedType) -> ffi::py_Type {
    ffi::py_Type::try_from(value).expect("predefined PocketPy type ID fits py_Type")
}

pub type Callback = unsafe extern "C" fn(c_int, ffi::py_StackRef) -> bool;

pub struct NativeFunction {
    pub name: &'static CStr,
    pub callback: Callback,
}

pub struct NativeSignature {
    pub signature: &'static CStr,
    pub callback: Callback,
}

pub struct NativeIntConstant {
    pub name: &'static CStr,
    pub value: i64,
}

pub struct NativeTypeAlias {
    pub name: &'static CStr,
    pub value_type: ffi::py_PredefinedType,
}

pub enum NativeModuleKind {
    Create,
    Extend,
    ImportAndExtend,
}

pub struct NativeModule {
    pub name: &'static CStr,
    pub kind: NativeModuleKind,
    pub functions: &'static [NativeFunction],
    pub signatures: &'static [NativeSignature],
    pub int_constants: &'static [NativeIntConstant],
    pub type_aliases: &'static [NativeTypeAlias],
    pub initializer: Option<fn(Value)>,
}

/// Register eager core modules (`builtins`, `sys`) and install a lazy
/// import finder for every other [`NativeModule`] in `modules`.
///
/// The [`NativeModule`] struct layout is unchanged so module definitions do
/// not need to know whether they load eagerly or on first import.
pub fn register_modules(modules: &'static [NativeModule]) {
    let _ = REGISTERED_MODULES.set(modules);

    // Install the lazy finder BEFORE running eager initializers so that an
    // eager initializer (or `sys` setup) can import lazy modules if needed.
    // SAFETY: registration runs while the uniquely owned VM is active and
    // `py_callbacks()` returns the active VM's callback table.
    unsafe {
        (*py_callbacks()).lazyimport = Some(lazy_import_module);
    }

    // Only `builtins` and `sys` stay eager; every other module builds on first
    // import. Keep `builtins` before `sys` so `sys` setup sees all builtins.
    for eager_name in [c"builtins", c"sys"] {
        if let Some(module) = find_module(modules, eager_name) {
            let object = materialize_module(module, modules);
            assert!(
                !object.is_null(),
                "eager native module failed to initialize"
            );
        }
    }

    // Publish currently loaded modules (`builtins`, `sys`, `__main__`, etc.)
    // into `sys.modules` without triggering any lazy module.
    // SAFETY: `sys` is already materialized above, so `py_import("sys")` hits
    // the cache and synchronizes `sys.modules` with the VM's loaded tree.
    unsafe {
        let _ = ffi::py_import(c"sys".as_ptr());
    }
}

fn find_module(modules: &'static [NativeModule], name: &CStr) -> Option<&'static NativeModule> {
    modules.iter().find(|module| module.name == name)
}

fn is_package_prefix(modules: &'static [NativeModule], name: &str) -> bool {
    modules.iter().any(|module| {
        module.name.to_str().ok().is_some_and(|full| {
            full.starts_with(name) && full.as_bytes().get(name.len()) == Some(&b'.')
        })
    })
}

fn materialize_module(
    module: &'static NativeModule,
    all_modules: &'static [NativeModule],
) -> ffi::py_GlobalRef {
    // SAFETY: runs while the uniquely owned VM is active. Module, function,
    // constant, and alias names have static storage; callbacks use PocketPy's
    // C ABI; predefined types live for the lifetime of the VM.
    unsafe {
        let object = match module.kind {
            NativeModuleKind::Create => {
                let existing = ffi::py_getmodule(module.name.as_ptr());
                if existing.is_null() {
                    if module
                        .name
                        .to_str()
                        .is_ok_and(|name| is_package_prefix(all_modules, name))
                    {
                        py_newpackage(module.name.as_ptr())
                    } else {
                        ffi::py_newmodule(module.name.as_ptr())
                    }
                } else {
                    existing
                }
            }
            NativeModuleKind::Extend => {
                let existing = ffi::py_getmodule(module.name.as_ptr());
                if existing.is_null() {
                    py_load_builtin_module(module.name.as_ptr())
                } else {
                    existing
                }
            }
            NativeModuleKind::ImportAndExtend => py_load_builtin_module(module.name.as_ptr()),
        };
        if object.is_null() {
            return ptr::null_mut();
        }
        if let Some(initializer) = module.initializer {
            initializer(Value { raw: object });
            if py_checkexc() {
                return ptr::null_mut();
            }
        }
        for function in module.functions {
            ffi::py_bindfunc(object, function.name.as_ptr(), Some(function.callback));
        }
        for function in module.signatures {
            ffi::py_bind(object, function.signature.as_ptr(), Some(function.callback));
        }
        for constant in module.int_constants {
            let value = ffi::py_pushtmp();
            ffi::py_newint(value, constant.value);
            ffi::py_setdict(object, ffi::py_name(constant.name.as_ptr()), value);
            ffi::py_pop();
        }
        for alias in module.type_aliases {
            ffi::py_setdict(
                object,
                ffi::py_name(alias.name.as_ptr()),
                ffi::py_tpobject(predefined_type(alias.value_type)),
            );
        }

        // `import os` must immediately expose `os.path` and populate
        // `sys.modules['os.path']`, matching CPython.
        if module.name == c"os" {
            ensure_os_path_attached(object, all_modules);
        }
        object
    }
}

/// Attach `os.path` when `os` is materialized (supporting both legacy `os.path`
/// and CPython-style `posixpath` module names).
unsafe fn ensure_os_path_attached(os_object: ffi::py_GlobalRef, modules: &'static [NativeModule]) {
    // SAFETY: caller guarantees `os_object` is the active VM's `os` module.
    unsafe {
        let existing_attr = ffi::py_getdict(os_object, ffi::py_name(c"path".as_ptr()));
        if !existing_attr.is_null()
            && ffi::py_istype(
                existing_attr,
                predefined_type(ffi::py_PredefinedType_tp_module),
            )
        {
            if ffi::py_getmodule(c"os.path".as_ptr()).is_null() {
                py_alias_module(c"os.path".as_ptr(), existing_attr);
            }
            return;
        }
        if let Some(os_path_mod) = find_module(modules, c"os.path") {
            let path_obj = if ffi::py_getmodule(c"os.path".as_ptr()).is_null() {
                materialize_module(os_path_mod, modules)
            } else {
                ffi::py_getmodule(c"os.path".as_ptr())
            };
            if !path_obj.is_null() {
                ffi::py_setdict(os_object, ffi::py_name(c"path".as_ptr()), path_obj);
            }
            return;
        }
        if let Some(posixpath_mod) = find_module(modules, c"posixpath") {
            let path_obj = if ffi::py_getmodule(c"posixpath".as_ptr()).is_null() {
                materialize_module(posixpath_mod, modules)
            } else {
                ffi::py_getmodule(c"posixpath".as_ptr())
            };
            if !path_obj.is_null() {
                ffi::py_setdict(os_object, ffi::py_name(c"path".as_ptr()), path_obj);
                py_alias_module(c"os.path".as_ptr(), path_obj);
            }
        }
    }
}

unsafe extern "C" fn lazy_import_module(name_ptr: *const c_char) -> ffi::py_GlobalRef {
    if name_ptr.is_null() {
        return ptr::null_mut();
    }
    let Some(&modules) = REGISTERED_MODULES.get() else {
        return ptr::null_mut();
    };
    // SAFETY: PocketPy passes a valid NUL-terminated module name to `lazyimport`.
    let name_cstr = unsafe { CStr::from_ptr(name_ptr) };

    if let Some(module) = find_module(modules, name_cstr) {
        return materialize_module(module, modules);
    }

    if let Ok(name_str) = name_cstr.to_str()
        && is_package_prefix(modules, name_str)
    {
        // SAFETY: creating a real package parent (`is_package = true`) lets
        // PocketPy resolve dotted stdlib modules such as `http.client`,
        // `urllib.parse`, and `xml.etree.ElementTree`.
        return unsafe { py_newpackage(name_ptr) };
    }

    ptr::null_mut()
}

pub fn execute_module(module: Value, source: &str) -> bool {
    let Ok(source) = CString::new(source) else {
        return value_error(c"embedded module source contains a NUL byte");
    };
    // SAFETY: `module` is active and rooted globally, the source CString lives
    // through the call, and the static filename is NUL-terminated.
    unsafe {
        ffi::py_exec(
            source.as_ptr(),
            c"<rust-module>".as_ptr(),
            ffi::py_CompileMode_EXEC_MODE,
            module.raw,
        )
    }
}

pub fn create_type(module: Value, name: &'static CStr) -> ffi::py_Type {
    create_type_with_destructor(module, name, None)
}

pub fn create_type_with_destructor(
    module: Value,
    name: &'static CStr,
    destructor: ffi::py_Dtor,
) -> ffi::py_Type {
    // SAFETY: `module` is the active module object, `name` has static storage,
    // and the destructor, when present, follows PocketPy's userdata ABI.
    unsafe {
        ffi::py_newtype(
            name.as_ptr(),
            predefined_type(ffi::py_PredefinedType_tp_object),
            module.raw,
            destructor,
        )
    }
}

pub fn type_object(value_type: ffi::py_Type) -> Value {
    Value {
        // SAFETY: PocketPy type objects are process-global and remain valid for
        // the lifetime of the active VM.
        raw: unsafe { ffi::py_tpobject(value_type) },
    }
}

pub fn bind_type_signature(value_type: ffi::py_Type, signature: &'static CStr, callback: Callback) {
    // SAFETY: the type object is VM-global, the signature has static storage,
    // and the callback uses PocketPy's C ABI.
    unsafe {
        ffi::py_bind(
            ffi::py_tpobject(value_type),
            signature.as_ptr(),
            Some(callback),
        );
    };
}

pub fn bind_type_method(value_type: ffi::py_Type, name: &'static CStr, callback: Callback) {
    // SAFETY: the type is active, the name has static storage, and the callback
    // uses PocketPy's C ABI.
    unsafe { ffi::py_bindmethod(value_type, name.as_ptr(), Some(callback)) };
}

pub struct Arguments {
    count: usize,
    values: ffi::py_StackRef,
}

impl Arguments {
    /// # Safety
    ///
    /// `values` must point to the active callback's `PocketPy` argument stack,
    /// which contains at least `count` initialized values.
    pub unsafe fn from_raw(count: c_int, values: ffi::py_StackRef) -> Self {
        Self {
            count: usize::try_from(count).unwrap_or(0),
            values,
        }
    }

    pub fn require_arity(&self, minimum: usize, maximum: usize) -> bool {
        if self.count < minimum {
            return type_error(c"too few arguments");
        }
        if self.count > maximum {
            return type_error(c"too many arguments");
        }
        true
    }

    pub const fn get(&self, index: usize) -> Option<Value> {
        if index >= self.count {
            return None;
        }
        Some(Value {
            // SAFETY: `from_raw` establishes a stack containing `count` values,
            // and the bounds check above keeps this pointer within that stack.
            raw: unsafe { self.values.add(index) },
        })
    }
}

#[derive(Clone, Copy)]
pub struct Value {
    raw: ffi::py_Ref,
}

#[derive(Clone, Copy)]
pub struct ValueSnapshot {
    raw: ffi::py_TValue,
}

unsafe extern "C" {
    fn py_tpname(value_type: ffi::py_Type) -> *const c_char;
}

/// Mirror of the leading fields of `PocketPy`'s `PyObject` header so
/// `Value::has_dict` can verify that a heap object owns an attribute
/// dictionary (`slots == -1`) before touching `py_getdict` / `py_setdict`.
#[repr(C)]
struct ObjectHeader {
    value_type: ffi::py_Type,
    size: u8,
    marks: u8,
    slots: c_int,
}

const HAS_DICT: c_int = -1;

impl Value {
    /// # Safety
    ///
    /// `raw` must point to an initialized `PocketPy` value that remains alive
    /// for every use of the returned wrapper.
    pub const unsafe fn from_raw(raw: ffi::py_Ref) -> Self {
        Self { raw }
    }

    pub fn integer(self) -> Option<i64> {
        if !self.is_type(ffi::py_PredefinedType_tp_int) {
            return None;
        }
        // SAFETY: the exact type check above establishes an integer value.
        Some(unsafe { ffi::py_toint(self.raw) })
    }

    pub fn boolean(self) -> Option<bool> {
        if !self.is_type(ffi::py_PredefinedType_tp_bool) {
            return None;
        }
        // SAFETY: the exact type check above establishes a boolean value.
        Some(unsafe { ffi::py_tobool(self.raw) })
    }

    pub fn number(self) -> Option<f64> {
        if self.is_type(ffi::py_PredefinedType_tp_int)
            || self.is_type(ffi::py_PredefinedType_tp_float)
        {
            return self.cast_number().ok();
        }
        None
    }

    pub fn cast_number(self) -> Result<f64, ()> {
        let mut output = 0.0;
        // SAFETY: `self.raw` is initialized and `output` is writable. PocketPy
        // accepts integers or floats and raises TypeError for other types.
        if unsafe { ffi::py_castfloat(self.raw, &raw mut output) } {
            Ok(output)
        } else {
            Err(())
        }
    }

    pub fn equals(self, other: Self) -> Result<bool, ()> {
        // SAFETY: both values remain VM-rooted for the duration of equality,
        // which may invoke Python code and allocate.
        match unsafe { ffi::py_equal(self.raw, other.raw) } {
            -1 => Err(()),
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(()),
        }
    }

    pub fn less_than(self, other: Self) -> Result<bool, ()> {
        // SAFETY: both values remain VM-rooted for the duration of comparison,
        // which may invoke Python code and allocate.
        match unsafe { ffi::py_less(self.raw, other.raw) } {
            -1 => Err(()),
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(()),
        }
    }

    pub fn snapshot(self) -> ValueSnapshot {
        ValueSnapshot {
            // SAFETY: `self.raw` points to one initialized value. The snapshot
            // must not cross an allocating call before entering a `RootFrame`.
            raw: unsafe { *self.raw },
        }
    }

    pub fn is_none(self) -> bool {
        self.is_type(ffi::py_PredefinedType_tp_NoneType)
    }

    pub fn string(self) -> Option<String> {
        if !self.is_type(ffi::py_PredefinedType_tp_str) {
            return None;
        }
        let mut length = 0;
        // SAFETY: the exact type check establishes a string. PocketPy owns the
        // returned UTF-8 buffer for at least the duration of this callback.
        let data = unsafe { ffi::py_tostrn(self.raw, &raw mut length) };
        let length = usize::try_from(length).ok()?;
        if length == 0 {
            return Some(String::new());
        }
        // SAFETY: PocketPy returned `length` initialized bytes. Python strings
        // are represented as valid UTF-8 by PocketPy.
        let bytes = unsafe { slice::from_raw_parts(data.cast::<u8>(), length) };
        String::from_utf8(bytes.to_vec()).ok()
    }

    pub fn bytes(self) -> Option<Vec<u8>> {
        if !self.is_type(ffi::py_PredefinedType_tp_bytes) {
            return None;
        }
        let mut length = 0;
        // SAFETY: the exact type check establishes bytes. The returned buffer
        // remains valid until the next allocating VM operation, so copy it
        // before returning to safe Rust.
        let data = unsafe { ffi::py_tobytes(self.raw, &raw mut length) };
        let length = usize::try_from(length).ok()?;
        if length == 0 {
            return Some(Vec::new());
        }
        // SAFETY: PocketPy returned `length` initialized bytes.
        Some(unsafe { slice::from_raw_parts(data, length) }.to_vec())
    }

    pub fn truthy(self) -> bool {
        // SAFETY: every initialized PocketPy value supports truth conversion.
        unsafe { ffi::py_tobool(self.raw) }
    }

    pub fn is_type(self, value_type: ffi::py_PredefinedType) -> bool {
        // SAFETY: `self.raw` points to an initialized callback argument, and
        // predefined type identifiers fit PocketPy's `py_Type` representation.
        unsafe { ffi::py_istype(self.raw, predefined_type(value_type)) }
    }

    pub fn is_type_object(self, value_type: ffi::py_PredefinedType) -> bool {
        // SAFETY: `self.raw` is initialized and `py_tpobject` returns a
        // process-global type object for a predefined type.
        unsafe { ffi::py_isidentical(self.raw, ffi::py_tpobject(predefined_type(value_type))) }
    }

    pub fn is_instance(self, value_type: ffi::py_Type) -> bool {
        // SAFETY: `self.raw` is initialized and `value_type` identifies a live
        // type in the active VM.
        unsafe { ffi::py_isinstance(self.raw, value_type) }
    }

    pub fn value_type(self) -> ffi::py_Type {
        // SAFETY: `self.raw` points to one initialized PocketPy value.
        unsafe { ffi::py_typeof(self.raw) }
    }

    pub fn is_identical(self, other: Self) -> bool {
        // SAFETY: both values remain alive for the duration of the identity
        // comparison, which cannot allocate or invoke Python code.
        unsafe { ffi::py_isidentical(self.raw, other.raw) }
    }

    pub fn cast_integer(self) -> Result<i64, ()> {
        let mut output = 0;
        // SAFETY: `self.raw` is initialized and `output` is writable. PocketPy
        // raises TypeError when the value cannot be interpreted as an integer.
        if unsafe { ffi::py_castint(self.raw, &raw mut output) } {
            Ok(output)
        } else {
            Err(())
        }
    }

    pub fn list_len(self) -> Option<usize> {
        if !self.is_type(ffi::py_PredefinedType_tp_list) {
            return None;
        }
        // SAFETY: the exact type check above establishes a list.
        usize::try_from(unsafe { ffi::py_list_len(self.raw) }).ok()
    }

    pub fn list_item(self, index: usize) -> Option<Self> {
        let length = self.list_len()?;
        if index >= length {
            return None;
        }
        let index = c_int::try_from(index).ok()?;
        Some(Self {
            // SAFETY: the exact type and bounds checks establish a valid item.
            raw: unsafe { ffi::py_list_getitem(self.raw, index) },
        })
    }

    pub fn list_append(self, value: Self) {
        debug_assert!(self.is_type(ffi::py_PredefinedType_tp_list));
        // SAFETY: `self` is a list and both values remain VM-rooted for the
        // duration of the operation.
        unsafe { ffi::py_list_append(self.raw, value.raw) };
    }

    pub fn list_set(self, index: usize, value: Self) -> bool {
        let Some(length) = self.list_len() else {
            return false;
        };
        if index >= length {
            return false;
        }
        let Ok(index) = c_int::try_from(index) else {
            return false;
        };
        // SAFETY: the exact type and bounds checks establish a valid list slot.
        // PocketPy copies `value` before the mutation can invalidate item refs.
        unsafe { ffi::py_list_setitem(self.raw, index, value.raw) };
        true
    }

    pub fn list_delete(self, index: usize) -> bool {
        let Some(length) = self.list_len() else {
            return false;
        };
        if index >= length {
            return false;
        }
        let Ok(index) = c_int::try_from(index) else {
            return false;
        };
        // SAFETY: the exact type and bounds checks establish a valid list slot.
        unsafe { ffi::py_list_delitem(self.raw, index) };
        true
    }

    pub fn list_swap(self, first: usize, second: usize) -> bool {
        let Some(length) = self.list_len() else {
            return false;
        };
        if first >= length || second >= length {
            return false;
        }
        let (Ok(first), Ok(second)) = (c_int::try_from(first), c_int::try_from(second)) else {
            return false;
        };
        // SAFETY: the exact type and bounds checks establish two valid slots.
        unsafe { ffi::py_list_swap(self.raw, first, second) };
        true
    }

    pub fn tuple_len(self) -> Option<usize> {
        if !self.is_type(ffi::py_PredefinedType_tp_tuple) {
            return None;
        }
        // SAFETY: the exact type check above establishes a tuple.
        usize::try_from(unsafe { ffi::py_tuple_len(self.raw) }).ok()
    }

    pub fn tuple_item(self, index: usize) -> Option<Self> {
        let length = self.tuple_len()?;
        if index >= length {
            return None;
        }
        let index = c_int::try_from(index).ok()?;
        Some(Self {
            // SAFETY: the exact type and bounds checks establish a valid item.
            raw: unsafe { ffi::py_tuple_getitem(self.raw, index) },
        })
    }

    pub fn tuple_set(self, index: usize, value: Self) -> bool {
        let Some(length) = self.tuple_len() else {
            return false;
        };
        if index >= length {
            return false;
        }
        let Ok(index) = c_int::try_from(index) else {
            return false;
        };
        // SAFETY: the exact type and bounds checks establish a valid tuple
        // slot, and both values remain rooted during the assignment.
        unsafe { ffi::py_tuple_setitem(self.raw, index, value.raw) };
        true
    }

    pub fn dict_set(self, key: Self, value: Self) -> bool {
        debug_assert!(self.is_type(ffi::py_PredefinedType_tp_dict));
        // SAFETY: `self` is a dictionary and all values remain VM-rooted for
        // the duration of the operation.
        unsafe { ffi::py_dict_setitem(self.raw, key.raw, value.raw) }
    }

    fn has_dict(self) -> bool {
        // SAFETY: `self.raw` points to an initialized `py_TValue`. When
        // `is_ptr` is true, `_obj` points to a live `PyObject` whose prefix
        // layout matches `ObjectHeader`.
        unsafe {
            let value = &*self.raw;
            if !value.is_ptr {
                return false;
            }
            let header = value.__bindgen_anon_1._obj.cast::<ObjectHeader>();
            !header.is_null() && (*header).slots == HAS_DICT
        }
    }

    pub fn attribute(self, name: &'static CStr) -> Option<Self> {
        if !self.has_dict() {
            return None;
        }
        // SAFETY: `self` has an attribute dictionary and `name` has static
        // storage. The returned item remains valid until this object's
        // dictionary changes.
        let raw = unsafe { ffi::py_getdict(self.raw, ffi::py_name(name.as_ptr())) };
        (!raw.is_null()).then_some(Self { raw })
    }

    pub fn set_attribute(self, name: &'static CStr, value: Self) -> bool {
        if !self.has_dict() {
            // SAFETY: the VM is active; `type_name` is a static C string owned
            // by PocketPy and `name` has static storage.
            unsafe {
                let type_name = py_tpname(ffi::py_typeof(self.raw));
                let _ = ffi::py_exception(
                    predefined_type(ffi::py_PredefinedType_tp_AttributeError),
                    c"'%s' object has no attribute '%s'".as_ptr(),
                    type_name,
                    name.as_ptr(),
                );
            }
            return false;
        }
        // SAFETY: `self` has an attribute dictionary, both values are
        // initialized, and `name` has static storage.
        unsafe { ffi::py_setdict(self.raw, ffi::py_name(name.as_ptr()), value.raw) };
        true
    }

    #[expect(
        clippy::expect_used,
        reason = "Native slot callers use only indices 0 and 1, established by each type's fixed slot layout"
    )]
    pub fn slot(self, index: usize) -> Self {
        let index = c_int::try_from(index).expect("native object slot index fits c_int");
        Self {
            // SAFETY: callers use this only with native types and slot indices
            // established when those objects were created.
            raw: unsafe { ffi::py_getslot(self.raw, index) },
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "Native slot callers use only indices 0 and 1, established by each type's fixed slot layout"
    )]
    pub fn set_slot(self, index: usize, value: Self) {
        let index = c_int::try_from(index).expect("native object slot index fits c_int");
        // SAFETY: callers use this only with native types and slot indices
        // established when those objects were created.
        unsafe { ffi::py_setslot(self.raw, index, value.raw) };
    }

    #[expect(
        clippy::expect_used,
        reason = "Native slot callers use only indices 0 and 1, established by each type's fixed slot layout"
    )]
    pub fn set_slot_snapshot(self, index: usize, value: ValueSnapshot) {
        let index = c_int::try_from(index).expect("native object slot index fits c_int");
        // SAFETY: the snapshot contains one initialized value and the native
        // object owns the requested slot.
        unsafe { ffi::py_setslot(self.raw, index, (&raw const value.raw).cast_mut()) };
    }

    /// # Safety
    ///
    /// The value must be an object created with at least `size_of::<T>()`
    /// bytes of userdata initialized as `T`.
    pub unsafe fn userdata<T>(self) -> *mut T {
        // SAFETY: upheld by the caller as documented above.
        unsafe { ffi::py_touserdata(self.raw).cast::<T>() }
    }
}

impl ValueSnapshot {
    pub const fn value(&self) -> Value {
        Value {
            raw: (&raw const self.raw).cast_mut(),
        }
    }
}

pub fn global_list(index: c_int) -> Value {
    assert!((0..8).contains(&index), "PocketPy global register index");
    // SAFETY: the VM is active and its eight global scratch registers have
    // stable addresses. Replacing one with a list keeps that list GC-rooted.
    let raw = unsafe { ffi::py_getreg(index) };
    // SAFETY: `raw` is the stable writable register obtained above.
    unsafe { ffi::py_newlist(raw) };
    Value { raw }
}

pub fn global_tuple(index: c_int, length: usize) -> Option<Value> {
    assert!((0..8).contains(&index), "PocketPy global register index");
    let length = c_int::try_from(length).ok()?;
    // SAFETY: the VM is active, the register has a stable writable address,
    // and callers initialize every tuple slot before exposing the value.
    let raw = unsafe { ffi::py_getreg(index) };
    // SAFETY: `raw` is writable and `length` was checked to fit PocketPy.
    unsafe { ffi::py_newtuple(raw, length) };
    Some(Value { raw })
}

pub fn global_string_bytes(index: c_int, value: &[u8]) -> Option<Value> {
    assert!((0..8).contains(&index), "PocketPy global register index");
    let length = c_int::try_from(value.len()).ok()?;
    // SAFETY: the register has a stable address and PocketPy reserves exactly
    // `length` bytes plus a trailing NUL for the new string.
    let raw = unsafe { ffi::py_getreg(index) };
    // SAFETY: `raw` is the stable writable register obtained above.
    let destination = unsafe { ffi::py_newstrn(raw, length) };
    if !value.is_empty() {
        // SAFETY: both regions cover `value.len()` bytes and do not overlap.
        unsafe { ptr::copy_nonoverlapping(value.as_ptr(), destination.cast(), value.len()) };
    }
    Some(Value { raw })
}

pub fn global_integer(index: c_int, value: i64) -> Value {
    assert!((0..8).contains(&index), "PocketPy global register index");
    // SAFETY: the VM is active and the selected global register has a stable
    // writable address.
    let raw = unsafe { ffi::py_getreg(index) };
    // SAFETY: `raw` is the stable writable register obtained above.
    unsafe { ffi::py_newint(raw, value) };
    Value { raw }
}

pub fn global_number(index: c_int, value: f64) -> Value {
    assert!((0..8).contains(&index), "PocketPy global register index");
    // SAFETY: the VM is active and the selected global register has a stable
    // writable address.
    let raw = unsafe { ffi::py_getreg(index) };
    // SAFETY: `raw` is the stable writable register obtained above.
    unsafe { ffi::py_newfloat(raw, value) };
    Value { raw }
}

pub fn call_one_bool(function: Value, argument: Value) -> Result<bool, ()> {
    // Copy both values before PocketPy grows its stack for the call. Their
    // owning Python objects remain rooted by the active callback arguments or
    // containers, while these local trivial values give `py_call` stable refs.
    // SAFETY: `function` points to an initialized, rooted value.
    let mut function = unsafe { *function.raw };
    // SAFETY: `argument` points to an initialized, rooted value.
    let mut argument = unsafe { *argument.raw };
    // SAFETY: both local values are initialized and form a one-element argv.
    if !unsafe { ffi::py_call(&raw mut function, 1, &raw mut argument) } {
        return Err(());
    }
    let returned = Value {
        // SAFETY: a successful call initializes PocketPy's return register.
        raw: unsafe { ffi::py_retval() },
    };
    let Some(value) = returned.boolean() else {
        type_error(c"predicate must return bool");
        return Err(());
    };
    Ok(value)
}

pub fn call(function: Value, arguments: &[Value]) -> bool {
    let Ok(count) = c_int::try_from(arguments.len()) else {
        return type_error(c"too many native call arguments");
    };
    // Copy every trivial value before entering PocketPy. The original values
    // remain rooted by their callback stack or owning containers, and the
    // local contiguous array stays at a stable address for the call.
    // SAFETY: `function` points to an initialized, rooted value.
    let mut function = unsafe { *function.raw };
    let mut copied = arguments
        .iter()
        // SAFETY: every argument points to an initialized, rooted value.
        .map(|value| unsafe { *value.raw })
        .collect::<Vec<_>>();
    // SAFETY: `function` and all `count` argument values are initialized. An
    // empty slice is accepted with argc zero; current callers always pass self.
    unsafe { ffi::py_call(&raw mut function, count, copied.as_mut_ptr()) }
}

pub fn call_type(value_type: ffi::py_Type, arguments: &[Value]) -> bool {
    let Ok(count) = c_int::try_from(arguments.len()) else {
        return type_error(c"too many native call arguments");
    };
    let mut copied = arguments
        .iter()
        // SAFETY: every argument points to an initialized, rooted value.
        .map(|value| unsafe { *value.raw })
        .collect::<Vec<_>>();
    // SAFETY: `value_type` identifies a live type and the local contiguous
    // argument array contains `count` initialized values.
    unsafe { ffi::py_tpcall(value_type, count, copied.as_mut_ptr()) }
}

pub fn optional_attribute(
    roots: &mut RootFrame,
    object: Value,
    name: &'static CStr,
) -> Result<Option<Value>, ()> {
    // SAFETY: `object` is rooted and `name` has static storage. A successful
    // lookup initializes the return register, which is copied immediately.
    if unsafe { ffi::py_getattr(object.raw, ffi::py_name(name.as_ptr())) } {
        return Ok(Some(roots.copy_returned()));
    }
    // Missing optional hooks are expected. Preserve every other exception,
    // including failures raised by a user-defined `__getattr__`.
    // SAFETY: the VM has an active exception from the failed lookup above.
    if unsafe { ffi::py_matchexc(predefined_type(ffi::py_PredefinedType_tp_AttributeError)) } {
        // SAFETY: the matched AttributeError is intentionally discarded and
        // no stack unwinding point is required for `py_getattr`.
        unsafe { ffi::py_clearexc(ptr::null_mut()) };
        Ok(None)
    } else {
        Err(())
    }
}

pub fn clear_exception() {
    // SAFETY: callers use this only to implement an explicitly documented
    // fallback after a failed PocketPy operation.
    unsafe { ffi::py_clearexc(ptr::null_mut()) };
}

/// A LIFO frame for `PocketPy` temporary stack roots.
///
/// Values created by native callbacks must live on `PocketPy`'s stack—not only
/// on Rust's stack—while later VM calls may allocate. This frame owns those
/// roots and releases them in one place when the callback finishes.
pub struct RootFrame {
    count: usize,
}

impl RootFrame {
    pub const fn new() -> Self {
        Self { count: 0 }
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "Each counted root occupies a 24-byte VM stack slot, so allocated roots cannot exhaust usize"
    )]
    fn push(&mut self) -> Value {
        // SAFETY: native callbacks run with the VM active. Each successful
        // push is paired with one `py_pop` in this frame's `Drop`.
        let raw = unsafe { ffi::py_pushtmp() };
        self.count += 1;
        Value { raw }
    }

    pub fn top(&self) -> Option<Value> {
        if self.count == 0 {
            return None;
        }
        Some(Value {
            // SAFETY: this frame has a live root and no later frame is active,
            // so the frame's last root remains at the top of the stack.
            raw: unsafe { ffi::py_peek(-1) },
        })
    }

    pub fn copy_returned(&mut self) -> Value {
        // Copy the return register before any other PocketPy call can replace
        // it. The copied value is then installed in a VM-visible root.
        // SAFETY: callers invoke this only after a successful VM operation.
        let returned = unsafe { *ffi::py_retval() };
        let root = self.push();
        // SAFETY: `root.raw` points to writable storage for one value.
        unsafe { ptr::write(root.raw, returned) };
        root
    }

    pub fn copy(&mut self, value: Value) -> Value {
        // Copy before pushing because a VM stack growth could otherwise move
        // the source slot supplied by another temporary root.
        // SAFETY: `value` points to an initialized, currently rooted value.
        let copied = unsafe { *value.raw };
        let root = self.push();
        // SAFETY: `root.raw` points to writable storage for one value.
        unsafe { ptr::write(root.raw, copied) };
        root
    }

    pub fn restore(&mut self, snapshot: ValueSnapshot) -> Value {
        let root = self.push();
        // SAFETY: `root.raw` points to writable storage for one value. The
        // caller guarantees no allocation occurred while the snapshot was
        // temporarily unrooted.
        unsafe { ptr::write(root.raw, snapshot.raw) };
        root
    }

    pub fn string(&mut self, value: &str) -> Option<Value> {
        let length = c_int::try_from(value.len()).ok()?;
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage and PocketPy reserves
        // exactly `length` bytes plus its trailing NUL.
        let destination = unsafe { ffi::py_newstrn(root.raw, length) };
        if !value.is_empty() {
            // SAFETY: both buffers are valid for `value.len()` bytes and do
            // not overlap.
            unsafe {
                ptr::copy_nonoverlapping(value.as_ptr(), destination.cast::<u8>(), value.len());
            };
        }
        Some(root)
    }

    pub fn bytes(&mut self, value: &[u8]) -> Option<Value> {
        let length = c_int::try_from(value.len()).ok()?;
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage and PocketPy reserves
        // exactly `length` bytes.
        let destination = unsafe { ffi::py_newbytes(root.raw, length) };
        if !value.is_empty() {
            // SAFETY: both buffers are valid for `value.len()` bytes and do
            // not overlap.
            unsafe { ptr::copy_nonoverlapping(value.as_ptr(), destination, value.len()) };
        }
        Some(root)
    }

    pub fn integer(&mut self, value: i64) -> Value {
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage.
        unsafe { ffi::py_newint(root.raw, value) };
        root
    }

    pub fn number(&mut self, value: f64) -> Value {
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage.
        unsafe { ffi::py_newfloat(root.raw, value) };
        root
    }

    pub fn boolean(&mut self, value: bool) -> Value {
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage.
        unsafe { ffi::py_newbool(root.raw, value) };
        root
    }

    pub fn none(&mut self) -> Value {
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage.
        unsafe { ffi::py_newnone(root.raw) };
        root
    }

    pub fn list(&mut self) -> Value {
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage.
        unsafe { ffi::py_newlist(root.raw) };
        root
    }

    pub fn tuple(&mut self, length: usize) -> Option<Value> {
        let length = c_int::try_from(length).ok()?;
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage and every tuple slot is
        // initialized by the caller before the tuple becomes observable.
        unsafe { ffi::py_newtuple(root.raw, length) };
        Some(root)
    }

    pub fn dict(&mut self) -> Value {
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage.
        unsafe { ffi::py_newdict(root.raw) };
        root
    }

    pub fn object(&mut self, value_type: ffi::py_Type) -> Value {
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage. A slot count of -1 gives
        // the object a normal attribute dictionary and no userdata is needed.
        unsafe { ffi::py_newobject(root.raw, value_type, -1, 0) };
        root
    }

    pub fn object_with_userdata<T: Copy>(
        &mut self,
        value_type: ffi::py_Type,
        slots: c_int,
        userdata: T,
    ) -> Option<Value> {
        if slots < -1 {
            return None;
        }
        let size = c_int::try_from(mem::size_of::<T>()).ok()?;
        let root = self.push();
        // SAFETY: `root` is writable VM stack storage. PocketPy allocates the
        // requested slots followed by `size_of::<T>()` userdata bytes, whose
        // alignment supports PocketPy's own pointer-sized native states.
        let destination = unsafe { ffi::py_newobject(root.raw, value_type, slots, size) };
        if !destination.addr().is_multiple_of(mem::align_of::<T>()) {
            return None;
        }
        // SAFETY: the allocation above reserved enough suitably aligned bytes
        // and `T: Copy` requires no destructor registration.
        unsafe { ptr::write(destination.cast::<T>(), userdata) };
        Some(root)
    }

    pub fn dict_get(&mut self, dict: Value, key: Value) -> Result<Option<Value>, ()> {
        debug_assert!(dict.is_type(ffi::py_PredefinedType_tp_dict));
        // SAFETY: `dict` and `key` remain rooted throughout the operation.
        match unsafe { ffi::py_dict_getitem(dict.raw, key.raw) } {
            -1 => Err(()),
            0 => Ok(None),
            1 => Ok(Some(self.copy_returned())),
            _ => Err(()),
        }
    }
}

impl Drop for RootFrame {
    fn drop(&mut self) {
        for _ in 0..self.count {
            // SAFETY: `count` exactly tracks roots pushed by this frame and
            // frames are dropped in lexical LIFO order.
            unsafe { ffi::py_pop() };
        }
    }
}

pub type DictCallback = unsafe extern "C" fn(ffi::py_Ref, ffi::py_Ref, *mut c_void) -> bool;

pub fn dict_apply(dict: Value, callback: DictCallback, context: *mut c_void) -> bool {
    debug_assert!(dict.is_type(ffi::py_PredefinedType_tp_dict));
    // SAFETY: `dict` remains rooted for the call and `context` is supplied by
    // the caller with a lifetime covering the synchronous traversal.
    unsafe { ffi::py_dict_apply(dict.raw, Some(callback), context) }
}

pub fn return_value(value: Value) -> bool {
    // SAFETY: the value and return register are initialized storage for one
    // `py_TValue`; `ptr::copy` permits overlap.
    unsafe { ptr::copy(value.raw, ffi::py_retval(), 1) };
    true
}

pub fn return_string(value: &str) -> bool {
    return_string_bytes(value.as_bytes())
}

pub fn return_string_bytes(value: &[u8]) -> bool {
    let Ok(length) = c_int::try_from(value.len()) else {
        return type_error(c"return string is too large");
    };
    // SAFETY: the VM is active during a callback. `py_newstrn` reserves exactly
    // `length` writable bytes in the return register.
    let destination = unsafe { ffi::py_newstrn(ffi::py_retval(), length) };
    if !value.is_empty() {
        // SAFETY: both regions are valid for `value.len()` bytes and do not
        // overlap; PocketPy owns the destination after this copy.
        unsafe { ptr::copy_nonoverlapping(value.as_ptr(), destination.cast::<u8>(), value.len()) };
    }
    true
}

pub fn return_string_list(values: &[String]) -> bool {
    // Global scratch registers have stable addresses and remain VM roots while
    // list appends allocate. This avoids retaining pointers into PocketPy's
    // movable value stack when a callback returns many strings.
    // SAFETY: the VM is active and register zero exists for its lifetime.
    let list = unsafe { ffi::py_getreg(0) };
    // SAFETY: the VM is active and register one exists for its lifetime.
    let item = unsafe { ffi::py_getreg(1) };
    // SAFETY: `list` is a stable, writable global register.
    unsafe { ffi::py_newlist(list) };
    for value in values {
        let Ok(length) = c_int::try_from(value.len()) else {
            return type_error(c"return string is too large");
        };
        // SAFETY: `item` is writable and `length` matches the source buffer.
        let destination = unsafe { ffi::py_newstrn(item, length) };
        if !value.is_empty() {
            // SAFETY: PocketPy reserved exactly `value.len()` writable bytes
            // and the source and destination do not overlap.
            unsafe {
                ptr::copy_nonoverlapping(value.as_ptr(), destination.cast::<u8>(), value.len());
            };
        }
        // SAFETY: both scratch registers contain initialized, globally rooted
        // values and `list` is a list for the duration of this callback.
        unsafe { ffi::py_list_append(list, item) };
    }
    // SAFETY: both locations contain initialized values and do not overlap.
    unsafe { ptr::copy_nonoverlapping(list, ffi::py_retval(), 1) };
    true
}

pub fn return_bytes(value: &[u8]) -> bool {
    let mut roots = RootFrame::new();
    let Some(value) = roots.bytes(value) else {
        return value_error(c"return bytes are too large");
    };
    return_value(value)
}

pub fn return_number(value: f64) -> bool {
    let mut roots = RootFrame::new();
    let value = roots.number(value);
    return_value(value)
}

pub fn type_error(message: &'static CStr) -> bool {
    // SAFETY: the VM is active during a callback. The format string and message
    // have static storage and match PocketPy's `%s` vararg contract.
    unsafe {
        ffi::py_exception(
            predefined_type(ffi::py_PredefinedType_tp_TypeError),
            c"%s".as_ptr(),
            message.as_ptr(),
        )
    }
}

pub fn runtime_error(message: &'static CStr) -> bool {
    // SAFETY: the VM is active during a callback. The format string and message
    // have static storage and match PocketPy's `%s` vararg contract.
    unsafe {
        ffi::py_exception(
            predefined_type(ffi::py_PredefinedType_tp_RuntimeError),
            c"%s".as_ptr(),
            message.as_ptr(),
        )
    }
}

#[cfg(feature = "http")]
pub fn os_error(message: &'static CStr) -> bool {
    // SAFETY: the VM is active during a callback. The format string and message
    // have static storage and match PocketPy's `%s` vararg contract.
    unsafe {
        ffi::py_exception(
            predefined_type(ffi::py_PredefinedType_tp_OSError),
            c"%s".as_ptr(),
            message.as_ptr(),
        )
    }
}

pub fn value_error(message: &'static CStr) -> bool {
    // SAFETY: the VM is active during a callback. The format string and message
    // have static storage and match PocketPy's `%s` vararg contract.
    unsafe {
        ffi::py_exception(
            predefined_type(ffi::py_PredefinedType_tp_ValueError),
            c"%s".as_ptr(),
            message.as_ptr(),
        )
    }
}

#[cfg_attr(
    not(feature = "formats"),
    allow(
        dead_code,
        reason = "Used by feature-gated format modules and upcoming core module updates"
    )
)]
pub fn value_error_message(message: &str) -> bool {
    let message = CString::new(message)
        .unwrap_or_else(|_| c"invalid value (error contains a NUL byte)".to_owned());
    // SAFETY: the VM is active during a callback. PocketPy consumes the
    // temporary NUL-terminated message synchronously through its `%s` format.
    unsafe {
        ffi::py_exception(
            predefined_type(ffi::py_PredefinedType_tp_ValueError),
            c"%s".as_ptr(),
            message.as_ptr(),
        )
    }
}

pub fn stop_iteration() -> bool {
    // SAFETY: the VM is active during a callback and the empty message has
    // static storage.
    unsafe {
        ffi::py_exception(
            predefined_type(ffi::py_PredefinedType_tp_StopIteration),
            c"%s".as_ptr(),
            c"".as_ptr(),
        )
    }
}

pub fn index_error(message: &'static CStr) -> bool {
    // SAFETY: the VM is active during a callback. The format string and message
    // have static storage and match PocketPy's `%s` vararg contract.
    unsafe {
        ffi::py_exception(
            predefined_type(ffi::py_PredefinedType_tp_IndexError),
            c"%s".as_ptr(),
            message.as_ptr(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use kipferl_pocketpy_sys as ffi;

    use super::{RootFrame, Value, clear_exception, predefined_type, type_object};
    use crate::Vm;

    const TEST_NAME: &str =
        "native::tests::value_attribute_and_set_attribute_guard_values_without_dict";
    const CHILD_ENV: &str = "KIPFERL_TEST_NATIVE_ATTR_VM";

    #[test]
    fn value_attribute_and_set_attribute_guard_values_without_dict() {
        if std::env::var_os(CHILD_ENV).is_some() {
            check_value_dict_guards();
            return;
        }
        let output = std::env::current_exe()
            .and_then(|program| {
                Command::new(program)
                    .args(["--exact", TEST_NAME])
                    .env(CHILD_ENV, "1")
                    .output()
            })
            .expect("spawn child test process");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "stdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("1 passed"), "{stdout}");
    }

    fn check_value_dict_guards() {
        let vm = Vm::initialize();
        assert!(vm.is_ok(), "child test process starts a fresh VM");

        let mut roots = RootFrame::new();
        let value = roots.integer(42);
        let mut non_dict_values = vec![
            roots.none(),
            roots.boolean(true),
            roots.integer(7),
            roots.list(),
            roots.dict(),
        ];
        if let Some(text) = roots.string("hello") {
            non_dict_values.push(text);
        }
        if let Some(tuple) = roots.tuple(0) {
            non_dict_values.push(tuple);
        }
        assert_eq!(non_dict_values.len(), 7);
        for target in non_dict_values {
            assert!(
                target.attribute(c"_kipferl_missing").is_none(),
                "non-dict value must report no own attribute"
            );
            assert!(
                !target.set_attribute(c"_kipferl_missing", value),
                "non-dict value must refuse set_attribute"
            );
            // SAFETY: VM is active and `set_attribute` raised AttributeError.
            let matched = unsafe {
                ffi::py_matchexc(predefined_type(ffi::py_PredefinedType_tp_AttributeError))
            };
            assert!(matched, "non-dict set_attribute must raise AttributeError");
            clear_exception();
        }

        // Modules, classes, and dict-backed instances own attribute dictionaries.
        // SAFETY: the VM is active and `builtins` is always registered.
        let builtins_raw = unsafe { ffi::py_getmodule(c"builtins".as_ptr()) };
        assert!(!builtins_raw.is_null());
        let builtins = Value { raw: builtins_raw };
        let value_error = type_object(predefined_type(ffi::py_PredefinedType_tp_ValueError));
        assert!(super::call_type(
            predefined_type(ffi::py_PredefinedType_tp_ValueError),
            &[],
        ));
        let instance = roots.copy_returned();
        for target in [builtins, value_error, instance] {
            assert!(target.set_attribute(c"_kipferl_native_attr_test", value));
            let fetched = target.attribute(c"_kipferl_native_attr_test");
            assert_eq!(fetched.and_then(Value::integer), Some(42));
        }
    }
}
