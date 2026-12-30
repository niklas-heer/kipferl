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
}

python_module!(LINECACHE, c"linecache", "python/linecache.py");
python_module!(WARNINGS, c"warnings", "python/warnings.py");
python_module!(TEXTWRAP, c"textwrap", "python/textwrap.py");
python_module!(ARGPARSE, c"argparse", "python/argparse.py");
python_module!(DATETIME, c"datetime", "python/datetime.py");
python_module!(ZONEINFO, c"zoneinfo", "python/zoneinfo.py");
