//! Standard library modules that are written in Python.
//!
//! Sources adapted from `CPython` keep its licence notice; see
//! `python/LICENSE-PSF.txt`.

use std::ffi::CStr;

use super::py_api;
use crate::native::{NativeModule, NativeModuleKind};

fn load(name: &'static CStr, source: &str) {
    if let Some(module) = py_api::module(name) {
        py_api::run_source(module, name, source);
    }
}

/// Load a module and the modules inside it. A parent that has content of its own
/// is no package for the engine, so its children have to exist before a
/// program can name them.
fn load_with_child(name: &'static CStr, source: &str, child: &'static CStr, child_source: &str) {
    let inner = py_api::new_module(child);
    py_api::run_source(inner, child, child_source);
    load(name, source);
    if let (Some(outer), Some(attribute)) = (
        py_api::module(name),
        child
            .to_bytes()
            .iter()
            .rposition(|byte| *byte == b'.')
            .and_then(|dot| child.to_bytes_with_nul().get(dot.saturating_add(1)..))
            .and_then(|text| CStr::from_bytes_with_nul(text).ok()),
    ) {
        let _ = outer.set_dict(attribute, &inner.to_py());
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
            initializer: Some(|_| load($name, include_str!($file))),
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
                    include_str!($file),
                    $child,
                    include_str!($child_file),
                );
            }),
        };
    };
}

python_module!(LINECACHE, c"linecache", "python/linecache.py");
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
python_module!(DIFFLIB, c"difflib", "python/difflib.py");
python_module!(ENUM, c"enum", "python/enum.py");
python_module!(FUNCTOOLS, c"functools", "python/functools.py");
python_module!(KEYWORD, c"keyword", "python/keyword.py");
python_module!(LOGGING, c"logging", "python/logging.py");
python_module!(REPRLIB, c"reprlib", "python/reprlib.py");
python_module!(SHLEX, c"shlex", "python/shlex.py");
python_module!(STRING, c"string", "python/string.py");
python_module!(TYPES, c"types", "python/types.py");
