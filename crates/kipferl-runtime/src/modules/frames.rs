//! Read-only access to the engine's Python call stack.
//!
//! `warnings`, `logging`, `inspect`, and `traceback` need the file, line, and
//! function of a caller. The private module `_kipferl_frames` offers exactly
//! that and nothing that could change a frame.

use std::ffi::{CStr, c_char, c_int};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{self, Kept, Py, bind, callback};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"_kipferl_frames",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

/// The start of `py_Frame`; only the link to the caller is read.
#[repr(C)]
struct Frame {
    back: *mut Self,
}

unsafe extern "C" {
    fn py_inspect_currentframe() -> *mut Frame;
    fn py_Frame_sourceloc(frame: *mut Frame, line: *mut c_int) -> *const c_char;
    fn py_Frame_function(frame: *mut Frame) -> ffi::py_StackRef;
    fn py_Frame_newglobals(frame: *mut Frame, out: ffi::py_OutRef);
}

fn initialize(_module: Value) {
    if let Some(module) = py_api::module(c"_kipferl_frames") {
        bind(module, c"frame(level)", frame);
    }
}

// Describe the caller `level` steps above the calling Python function as
// (file, line, function, module), or None above the outermost frame.
callback!(frame, |arguments| {
    let level = arguments.get(0)?.index()?;
    // SAFETY: a native callback runs below a live Python frame. Frames form a
    // null-terminated list through their first field and outlive this call.
    let mut current = unsafe { py_inspect_currentframe() };
    for _ in 0..level {
        if current.is_null() {
            return Ok(Py::None);
        }
        // SAFETY: `current` is a live frame, checked just above.
        current = unsafe { (*current).back };
    }
    if current.is_null() {
        return Ok(Py::None);
    }
    let mut line = 0;
    // SAFETY: `current` is a live frame; the file name belongs to its code.
    let file = unsafe {
        let file = py_Frame_sourceloc(current, &raw mut line);
        CStr::from_ptr(file).to_string_lossy().into_owned()
    };
    // SAFETY: `current` is live. A null result marks module-level code, and
    // any other result points to the function on the VM stack.
    let function = unsafe {
        let function = py_Frame_function(current);
        if function.is_null() {
            None
        } else {
            py_api::Args::new(1, function).optional(0)
        }
    };
    let function = match function {
        Some(function) => function.lookup(c"__name__")?.map(Py::Obj),
        None => None,
    };
    let module = globals_name(current)?;
    Ok(Py::Tuple(vec![
        Py::from(file),
        Py::Int(i64::from(line)),
        function.unwrap_or_else(|| Py::from("<module>")),
        module,
    ]))
});

fn globals_name(frame: *mut Frame) -> py_api::PyResult<Py> {
    // SAFETY: the return register is writable and rooted; the engine stores a
    // mapping of the frame's globals there.
    let globals = unsafe {
        py_Frame_newglobals(frame, ffi::py_retval());
        py_api::Args::new(1, ffi::py_retval()).optional(0)
    };
    let Some(globals) = globals else {
        return Ok(Py::None);
    };
    let globals = Kept::new(globals);
    globals
        .get()
        .call_method(c"get", &[Py::from("__name__"), Py::None])
        .map(Py::Obj)
}
