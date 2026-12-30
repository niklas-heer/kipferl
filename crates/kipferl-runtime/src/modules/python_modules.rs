//! Standard library modules that are written in Python.
//!
//! Sources adapted from `CPython` keep its licence notice; see
//! `python/LICENSE-PSF.txt`.

use std::ffi::CStr;

use super::py_api;
use crate::native::{NativeModule, NativeModuleKind};

fn load_with_child(
    name: &'static CStr,
    run_parent: impl FnOnce(py_api::Obj),
    child: &'static CStr,
    run_child: impl FnOnce(py_api::Obj),
) {
    let inner = py_api::new_module(child);
    run_child(inner);
    if let Some(outer) = py_api::module(name) {
        run_parent(outer);
        if let Some(attribute) = child
            .to_bytes()
            .iter()
            .rposition(|byte| *byte == b'.')
            .and_then(|dot| child.to_bytes_with_nul().get(dot.saturating_add(1)..))
            .and_then(|text| CStr::from_bytes_with_nul(text).ok())
        {
            let _ = outer.set_dict(attribute, &inner.to_py());
        }
    }
}

macro_rules! python_module {
    ($constant:ident, $name:literal, $file:literal) => {
        pub(super) const $constant: NativeModule = NativeModule {
            name: $name,
            kind: NativeModuleKind::Create,
            functions: &[],
            signatures: &[],
            int_constants: &[],
            type_aliases: &[],
            initializer: Some(|_| {
                if let Some(module) = py_api::module($name) {
                    py_api::run_python_asset!(module, $name, $file);
                }
            }),
        };
    };
    ($constant:ident, $name:literal, $file:literal, $child:literal, $child_file:literal) => {
        pub(super) const $constant: NativeModule = NativeModule {
            name: $name,
            kind: NativeModuleKind::Create,
            functions: &[],
            signatures: &[],
            int_constants: &[],
            type_aliases: &[],
            initializer: Some(|_| {
                load_with_child(
                    $name,
                    |outer| py_api::run_python_asset!(outer, $name, $file),
                    $child,
                    |inner| py_api::run_python_asset!(inner, $child, $child_file),
                );
            }),
        };
    };
}

#[cfg(feature = "library")]
pub(super) use python_module;

python_module!(LINECACHE, c"linecache", "python/linecache.py");
python_module!(BISECT, c"bisect", "python/bisect.py");
python_module!(WARNINGS, c"warnings", "python/warnings.py");
python_module!(TEXTWRAP, c"textwrap", "python/textwrap.py");
python_module!(ARGPARSE, c"argparse", "python/argparse.py");
python_module!(DATETIME, c"datetime", "python/datetime.py");
python_module!(ZONEINFO, c"zoneinfo", "python/zoneinfo.py");
python_module!(
    COLLECTIONS,
    c"collections",
    "python/collections.py",
    c"collections.abc",
    "python/collections_abc.py"
);
python_module!(DATACLASSES, c"dataclasses", "python/dataclasses.py");
python_module!(DIFFLIB, c"difflib", "python/difflib.py");
python_module!(ENUM, c"enum", "python/enum.py");
python_module!(FUNCTOOLS, c"functools", "python/functools.py");
python_module!(KEYWORD, c"keyword", "python/keyword.py");
python_module!(LOGGING, c"logging", "python/logging.py");
python_module!(REPRLIB, c"reprlib", "python/reprlib.py");
python_module!(SHLEX, c"shlex", "python/shlex.py");
python_module!(STRING, c"string", "python/string.py");
python_module!(TYPES, c"types", "python/types.py");
