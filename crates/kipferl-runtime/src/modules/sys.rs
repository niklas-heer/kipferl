//! `sys`, and the setup of the file, error and signal layers it exposes.
use std::ffi::{CStr, CString};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    Error, Kept, Py, PyResult, callback, module, new_module, raise, run_source, type_error,
    value_error,
};
use super::{file_types, os_error, signal, temporary};
use crate::native::{NativeModule, NativeModuleKind, NativeSignature, Value};

const SIGNATURES: &[NativeSignature] = &[NativeSignature {
    signature: c"_kipferl_compile_module(source, filename)",
    callback: compile_module,
}];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"sys",
    kind: NativeModuleKind::Extend,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

const PLATFORM: &str = if cfg!(target_os = "macos") {
    "darwin"
} else {
    "linux"
};

const BYTE_ORDER: &str = if cfg!(target_endian = "little") {
    "little"
} else {
    "big"
};

fn initialize(_: Value) {
    assert!(setup().is_ok(), "sys setup failed");
}

fn setup() -> PyResult<()> {
    os_error::register();
    signal::register();
    file_types::register();
    temporary::register();
    run_source(
        new_module(c"_structseq"),
        c"_structseq.py",
        include_str!("python/structseq.py"),
    );
    let sys = module(c"sys").ok_or_else(|| raise(Error::Runtime, "sys is missing"))?;
    run_source(sys, c"sys.py", include_str!("python/sys.py"));
    let engine = sys
        .dict_attribute(c"version")
        .and_then(|version| version.string())
        .unwrap_or_default();
    let executable = std::env::current_exe()
        .ok()
        .and_then(|path| path.into_os_string().into_string().ok())
        .unwrap_or_default();
    let prefix = std::path::Path::new(&executable)
        .ancestors()
        .nth(2)
        .and_then(std::path::Path::to_str)
        .unwrap_or("/");
    let texts: [(&CStr, &str); 8] = [
        (c"platform", PLATFORM),
        (c"byteorder", BYTE_ORDER),
        (c"executable", &executable),
        (c"_base_executable", &executable),
        (c"prefix", prefix),
        (c"exec_prefix", prefix),
        (c"base_prefix", prefix),
        (c"base_exec_prefix", prefix),
    ];
    for (name, text) in texts {
        sys.set_dict(name, &Py::from(text))?;
    }
    let version = format!(
        "3.12.0 (Kipferl {}, PocketPy {engine})",
        env!("CARGO_PKG_VERSION")
    );
    sys.set_dict(c"version", &Py::from(version))?;
    let modules = sys.attribute(c"modules")?;
    modules.call_method(c"__setitem__", &[Py::from("sys"), sys.to_py()])?;
    file_types::install_standard_streams(sys)
}

callback!(
    /// Return non-dynamic module code for generated wrappers to execute in
    /// their current module via `exec(code)`, without replacing the module's
    /// namespace.
    compile_module,
    |arguments| {
        let text = |index, message| {
            arguments
                .get(index)?
                .string()
                .ok_or_else(|| type_error(message))
        };
        let source = text(0, "module source must be str")?;
        let filename = text(1, "module filename must be str")?;
        let (Ok(source), Ok(filename)) = (CString::new(source), CString::new(filename)) else {
            return Err(value_error(
                "module source or filename contains a NUL byte",
            ));
        };
        // SAFETY: the callback runs in the active VM and owns both terminated
        // strings throughout compilation, which never executes the code.
        let compiled = unsafe {
            ffi::py_compile(
                source.as_ptr(),
                filename.as_ptr(),
                ffi::py_CompileMode_EXEC_MODE,
                false,
            )
        };
        if !compiled {
            return Err(super::py_api::Raised);
        }
        // SAFETY: a successful compilation filled the return register.
        let code = Kept::new(unsafe { super::py_api::Obj::read(ffi::py_retval()) });
        Ok(code.get().to_py())
    }
);
