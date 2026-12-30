//! `sys`, and the setup of the file, error and signal layers it exposes.
use std::ffi::{CStr, CString, c_char};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    Error, Kept, Obj, Py, PyResult, callback, module, new_module, raise, run_python_asset,
    type_error, value_error,
};
use super::{abc, file_types, os_error, signal, temporary};
use crate::native::{NativeModule, NativeModuleKind, NativeSignature, Value};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"_kipferl_compile_module(source, filename)",
        callback: compile_module,
    },
    NativeSignature {
        signature: c"_kipferl_packed_program(folder, module_folders)",
        callback: packed_program,
    },
];

unsafe extern "C" {
    fn py_set_program_folder(folder: *const c_char, is_packed: bool);
    fn py_add_packed_folder(folder: *const c_char);
}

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
    abc::register();
    os_error::register();
    signal::register();
    file_types::register();
    temporary::register();
    let records = new_module(c"_structseq");
    file_types::method_like_function(records, c"_fill", fill);
    run_python_asset!(records, c"_structseq.py", "python/structseq.py");
    let sys = module(c"sys").ok_or_else(|| raise(Error::Runtime, "sys is missing"))?;
    run_python_asset!(sys, c"sys.py", "python/sys.py");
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
    /// Set the attributes of a record. A name can be empty, and there can be
    /// fewer values than names, or more.
    fill,
    |arguments| {
        let (record, names, values) = (arguments.get(0)?, arguments.get(1)?, arguments.get(2)?);
        let pairs = (0..).map_while(|index| Some((names.item(index)?, values.item(index)?)));
        for (name, value) in pairs {
            let name = CString::new(name.str_bytes().unwrap_or_default())
                .map_err(|_| value_error("a name contains a NUL byte"))?;
            if !name.is_empty() {
                record.set_dict(&name, &value.to_py())?;
            }
        }
        Ok(Py::None)
    }
);

callback!(
    /// Turn a program that `kipferl build` wrote as one Python file into a
    /// packed one. `folder` is `sys.path[0]`, which imports do not search, and
    /// `module_folders` are private folders with the packed modules.
    packed_program,
    |arguments| {
        let text = |value: Obj| {
            let text = value
                .string()
                .ok_or_else(|| type_error("folders must be str"))?;
            CString::new(text).map_err(|_| value_error("a folder contains a NUL byte"))
        };
        let folder = text(arguments.get(0)?)?;
        let module_folders = arguments
            .get(1)?
            .sequence()
            .ok_or_else(|| type_error("module folders must be a list"))?
            .into_iter()
            .map(text)
            .collect::<Result<Vec<_>, _>>()?;
        // SAFETY: the callback runs in the active VM, and the engine copies
        // the NUL-terminated texts.
        unsafe { py_set_program_folder(folder.as_ptr(), true) };
        for module_folder in module_folders {
            // SAFETY: as above.
            unsafe { py_add_packed_folder(module_folder.as_ptr()) };
        }
        Ok(Py::None)
    }
);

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
        let code = Kept::new(unsafe { Obj::read(ffi::py_retval()) });
        Ok(code.get().to_py())
    }
);
