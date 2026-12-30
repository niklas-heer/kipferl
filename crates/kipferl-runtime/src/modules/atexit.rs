//! `atexit` exit-callback registry and runner.
//!
//! Callbacks run in LIFO (last registered, first executed) order during
//! process shutdown, including after `SystemExit`, uncaught exceptions, and
//! uncaught `KeyboardInterrupt`. Programs that never import `atexit` pay only
//! a single atomic flag check at exit.

use std::ffi::{CStr, CString, c_int};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{Obj, Py, bind, callback, module, run_inline_asset, type_error};
use super::py_containers;
use crate::native::{NativeModule, NativeModuleKind, Value};
use crate::traceback;

unsafe extern "C" {
    fn py_peek(i: c_int) -> ffi::py_StackRef;
    fn py_push(src: ffi::py_Ref);
    fn py_pushnil();
    fn py_pushname(name: ffi::py_Name);
    fn py_vectorcall(argc: u16, kwargc: u16) -> bool;
}

static ATEXIT_LOADED: AtomicBool = AtomicBool::new(false);

#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r#"
def _setup(_invoke):
    callbacks = []

    def register(func, *args, **kwargs):
        if not callable(func):
            raise TypeError("the first argument must be callable")
        callbacks.append((func, args, kwargs))
        return func

    def unregister(func):
        for index in range(len(callbacks)):
            entry = callbacks[index]
            if entry is not None and func == entry[0]:
                callbacks[index] = None

    def _clear():
        callbacks.clear()

    def _ncallbacks():
        return len(callbacks)

    def _run_exitfuncs():
        index = len(callbacks)
        while index > 0:
            index -= 1
            if index >= len(callbacks):
                continue
            entry = callbacks[index]
            if entry is None:
                continue
            callbacks[index] = None
            _invoke(entry[0], entry[1], entry[2])
        callbacks.clear()

    return register, unregister, _clear, _ncallbacks, _run_exitfuncs


register, unregister, _clear, _ncallbacks, _run_exitfuncs = _setup(_invoke)
del _setup, _invoke
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"atexit",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    if let Some(atexit_module) = module(c"atexit") {
        ATEXIT_LOADED.store(true, Ordering::Release);
        bind(atexit_module, c"_invoke(func, args, kwargs)", invoke);
        run_inline_asset!(
            atexit_module,
            c"atexit.py",
            "inline/atexit.rs#SOURCE",
            SOURCE
        );
    }
}

/// Run all registered `atexit` callbacks in LIFO order before process teardown.
///
/// Returns immediately if `atexit` was never imported so startup and exit of
/// programs that do not use `atexit` pay zero extra VM work.
pub fn run_exitfuncs() {
    if !ATEXIT_LOADED.swap(false, Ordering::AcqRel) {
        return;
    }
    let Some(atexit_module) = module(c"atexit") else {
        return;
    };
    let Some(runner) = atexit_module.dict_attribute(c"_run_exitfuncs") else {
        return;
    };
    // SAFETY: capture the stack pointer before calling into Python so any
    // unexpected failure can unwind cleanly.
    let saved_sp = unsafe { py_peek(0) };
    if runner.call(&[]).is_err() {
        // SAFETY: clear any unexpected error during exit teardown.
        unsafe { ffi::py_clearexc(saved_sp) };
    }
}

callback!(invoke, |arguments| {
    let func = arguments.get(0)?;
    let args = arguments.get(1)?;
    let kwargs = arguments.get(2)?;

    let positional = args.sequence().unwrap_or_default();
    let keyword_entries = py_containers::entries(&kwargs)?;
    let mut named_keywords = Vec::with_capacity(keyword_entries.len());
    for (key, value) in keyword_entries {
        let Some(name_str) = key.string() else {
            return Err(type_error("keywords must be strings"));
        };
        let Ok(cname) = CString::new(name_str) else {
            return Err(type_error("keyword name contains a NUL byte"));
        };
        // SAFETY: `cname` is NUL-terminated and the VM is active.
        let name = unsafe { ffi::py_name(cname.as_ptr()) };
        named_keywords.push((name, value));
    }

    let pos_count =
        u16::try_from(positional.len()).map_err(|_| type_error("too many arguments"))?;
    let kw_count = u16::try_from(named_keywords.len())
        .map_err(|_| type_error("too many keyword arguments"))?;

    // SAFETY: the VM stack is active; `py_peek(0)` records the current top of stack.
    let saved_sp = unsafe { py_peek(0) };
    // SAFETY: `func`, `positional`, and `named_keywords` are rooted in the
    // callback's own argument stack throughout preparation and `py_vectorcall`.
    let ok = unsafe {
        py_push(func.raw());
        py_pushnil();
        for item in &positional {
            py_push(item.raw());
        }
        for (name, value) in &named_keywords {
            py_pushname(*name);
            py_push(value.raw());
        }
        py_vectorcall(pos_count, kw_count)
    };
    if !ok {
        report_callback_exception(func, saved_sp);
    }
    Ok(Py::None)
});

fn report_callback_exception(func: Obj, saved_sp: ffi::py_StackRef) {
    let formatted_traceback = format_pending_exception();
    // SAFETY: unwind back to the saved stack frame and clear the exception
    // before formatting `repr(func)` or writing to `sys.stderr`.
    unsafe { ffi::py_clearexc(saved_sp) };

    let func_repr = func.repr().map_or_else(
        |_| {
            // SAFETY: ignore errors from a broken `__repr__` during exit reporting.
            unsafe { ffi::py_clearexc(saved_sp) };
            "<unknown>".to_owned()
        },
        |text| text.string().unwrap_or_else(|| "<unknown>".to_owned()),
    );

    let mut message = format!("Exception ignored in atexit callback: {func_repr}\n");
    if !formatted_traceback.is_empty() {
        message.push_str(&formatted_traceback);
        if !message.ends_with('\n') {
            message.push('\n');
        }
    }

    if !write_to_sys_stderr(&message, saved_sp) {
        crate::flush_output_streams();
        let mut stderr = io::stderr().lock();
        let _ = stderr.write_all(message.as_bytes());
        let _ = stderr.flush();
    }
}

fn format_pending_exception() -> String {
    // SAFETY: an exception is pending in the active VM; `py_formatexc` returns
    // null or a PocketPy-allocated NUL-terminated string owned by the caller.
    let raw = unsafe { ffi::py_formatexc() };
    if raw.is_null() {
        return String::new();
    }
    // SAFETY: `raw` is non-null and NUL-terminated; copy before freeing.
    let bytes = unsafe { CStr::from_ptr(raw) }.to_bytes();
    let text = String::from_utf8_lossy(bytes).into_owned();
    // SAFETY: `raw` came from PocketPy's allocator and is freed once.
    unsafe { ffi::py_free(raw.cast()) };
    traceback::hide_bootstrap_frames(&text)
}

fn write_to_sys_stderr(message: &str, saved_sp: ffi::py_StackRef) -> bool {
    let Some(sys_module) = module(c"sys") else {
        return false;
    };
    let Ok(stderr_obj) = sys_module.attribute(c"stderr") else {
        // SAFETY: clear any attribute error before falling back to OS stderr.
        unsafe { ffi::py_clearexc(saved_sp) };
        return false;
    };
    if stderr_obj.is_none() {
        return false;
    }
    if stderr_obj
        .call_method(c"write", &[Py::from(message)])
        .is_err()
    {
        // SAFETY: clear any write error before falling back to OS stderr.
        unsafe { ffi::py_clearexc(saved_sp) };
        return false;
    }
    if let Ok(Some(flush)) = stderr_obj.lookup(c"flush")
        && flush.call(&[]).is_err()
    {
        // SAFETY: ignore flush failure on redirected `sys.stderr`.
        unsafe { ffi::py_clearexc(saved_sp) };
    }
    true
}
