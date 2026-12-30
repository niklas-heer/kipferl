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
        bind(module, c"caller(count)", caller);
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
    let (file, line) = location(current);
    let file = file.to_string_lossy().into_owned();
    let function = function_name(current)?;
    let module = globals_name(current)?;
    Ok(Py::Tuple(vec![
        Py::from(file),
        Py::Int(line),
        function,
        module,
    ]))
});

// Find the `count`th caller outside the file of the calling Python function,
// as (file, line, function, level). The outermost frame ends the search. This
// is one call, because `logging` needs it for every record.
callback!(caller, |arguments| {
    let count = arguments.get(0)?.index()?;
    // SAFETY: a native callback runs below a live Python frame. Frames form a
    // null-terminated list through their first field and outlive this call.
    let mut current = unsafe { py_inspect_currentframe() };
    if current.is_null() {
        return Ok(Py::None);
    }
    let own_file = location(current).0;
    let mut found = 0;
    let mut level = 0_i64;
    while found < count {
        // SAFETY: `current` is a live frame.
        let back = unsafe { (*current).back };
        if back.is_null() {
            break;
        }
        current = back;
        level = level.saturating_add(1);
        if location(current).0 != own_file {
            found = found.saturating_add(1);
        }
    }
    let (file, line) = location(current);
    let file = file.to_string_lossy().into_owned();
    Ok(Py::Tuple(vec![
        Py::from(file),
        Py::Int(line),
        function_name(current)?,
        Py::Int(level),
    ]))
});

/// The file and line of a live frame. The text belongs to the frame's code.
fn location<'frame>(frame: *mut Frame) -> (&'frame CStr, i64) {
    let mut line = 0;
    // SAFETY: every caller passes a live frame, and its code outlives the
    // native callback that uses the text.
    let file = unsafe { CStr::from_ptr(py_Frame_sourceloc(frame, &raw mut line)) };
    (file, i64::from(line))
}

fn function_name(current: *mut Frame) -> py_api::PyResult<Py> {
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
    Ok(function.unwrap_or_else(|| Py::from("<module>")))
}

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
