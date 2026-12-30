//! `tarfile`: `CPython`'s module in Python over the native `_deflate`.

use super::py_api;
use super::python_modules::python_module;
use crate::native::{NativeModule, NativeModuleKind};

python_module!(MODULE, c"tarfile", "python/tarfile.py");
