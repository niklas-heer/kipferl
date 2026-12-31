mod abc;
#[cfg(feature = "library")]
mod accounts;
mod ansi;
mod ansi_core;
mod args;
mod array;
mod atexit;
mod base64;
mod binascii;
mod builtin_methods;
mod builtins_compat;
mod bytearray;
mod bytes_methods;
mod calendar_core;
#[cfg(feature = "library")]
mod cmath;
#[cfg(feature = "library")]
mod cmath_core;
mod codec;
mod configparser;
mod contextlib;
mod copy;
mod csv;
mod datetime;
#[cfg(feature = "archives")]
mod deflate;
mod duration_core;
mod encoding_core;
mod errno;
mod file_types;
mod filesystem_core;
mod float_text;
mod fnmatch;
mod fnmatch_core;
mod frames;
mod gc;
mod glob;
#[cfg(feature = "archives")]
mod gzip;
#[cfg(feature = "crypto")]
mod hash_core;
#[cfg(feature = "crypto")]
mod hashlib;
mod heapq;
#[cfg(feature = "crypto")]
mod hmac;
#[cfg(feature = "http")]
mod http_client;
mod importlib;
#[cfg(feature = "interactive")]
mod input;
mod inspect;
mod io;
mod iso_time;
mod itertools;
mod json;
mod json_encode;
mod json_scan;
#[cfg(feature = "formats")]
mod kdl;
#[cfg(feature = "library")]
mod library;
mod number_methods;
mod operator;
mod os;
mod os_calls;
mod os_error;
mod os_path;
mod pathlib;
mod pickle;
mod pickle_names;
mod pickle_read;
mod pickle_write;
mod py_api;
mod py_containers;
mod python_modules;
mod random;
mod random_core;
mod re;
mod reduce;
mod regex_core;
mod secrets;
#[cfg(feature = "interactive")]
mod selection_tui;
mod shutil;
mod signal;
#[cfg(feature = "sqlite")]
mod sqlite3;
mod statistics;
mod statistics_core;
mod stream;
mod string_methods;
mod struct_module;
mod subprocess;
mod sys;
#[cfg(feature = "archives")]
mod tarfile;
mod tempfile;
mod temporary;
mod term;
mod term_core;
mod terminal_output;
mod terminal_text;
mod text_methods;
mod text_stream;
mod time;
mod time_format;
#[cfg(feature = "formats")]
mod toml;
#[cfg(feature = "formats")]
mod toml_core;
#[cfg(feature = "formats")]
mod tomllib;
mod tui;
mod tui_core;
mod typing;
#[cfg(feature = "library")]
mod unicodedata;
mod unittest;
mod urllib_parse;
mod uuid;
mod xml_etree;
mod xml_parser;
mod xml_scan;
#[cfg(feature = "formats")]
mod yaml;
#[cfg(feature = "archives")]
mod zipfile;
mod zone_core;

use std::ffi::CStr;

use crate::native::{NativeModule, register_modules};

/// `kipferl build` and `kipferl check` read these names, and the feature that an
/// entry needs, from a generated list. After a change here, run
/// `KIPFERL_UPDATE_MODULES=1 cargo test -p kipferl-runtime --test builtin_modules`.
const MODULES: &[NativeModule] = &[
    builtins_compat::MODULE,
    sys::MODULE,
    frames::MODULE,
    python_modules::LINECACHE,
    python_modules::BISECT,
    python_modules::WARNINGS,
    re::MODULE,
    python_modules::TEXTWRAP,
    python_modules::ARGPARSE,
    python_modules::LOGGING,
    python_modules::STRING,
    abc::MODULE,
    python_modules::COLLECTIONS,
    python_modules::DIFFLIB,
    python_modules::ENUM,
    python_modules::FUNCTOOLS,
    python_modules::KEYWORD,
    python_modules::REPRLIB,
    python_modules::SHLEX,
    python_modules::TYPES,
    datetime::NATIVE,
    python_modules::DATETIME,
    python_modules::ZONEINFO,
    json::NATIVE,
    json::MODULE,
    ansi::MODULE,
    struct_module::MODULE,
    array::MODULE,
    atexit::MODULE,
    args::MODULE,
    base64::MODULE,
    binascii::MODULE,
    tui::MODULE,
    copy::MODULE,
    reduce::MODULE,
    typing::MODULE,
    configparser::MODULE,
    contextlib::MODULE,
    importlib::MODULE,
    inspect::MODULE,
    io::MODULE,
    csv::MODULE,
    csv::CORE,
    python_modules::DATACLASSES,
    errno::MODULE,
    fnmatch::MODULE,
    os::MODULE,
    os::CORE,
    os::STAT,
    os_path::MODULE,
    pathlib::MODULE,
    pickle::MODULE,
    glob::MODULE,
    gc::MODULE,
    #[cfg(feature = "archives")]
    deflate::MODULE,
    #[cfg(feature = "archives")]
    gzip::MODULE,
    #[cfg(feature = "crypto")]
    hashlib::MODULE,
    heapq::MODULE,
    #[cfg(feature = "crypto")]
    hmac::MODULE,
    #[cfg(feature = "http")]
    http_client::MODULE,
    #[cfg(feature = "interactive")]
    input::MODULE,
    itertools::MODULE,
    #[cfg(feature = "formats")]
    kdl::MODULE,
    #[cfg(feature = "library")]
    accounts::GRP,
    #[cfg(feature = "library")]
    accounts::PWD,
    #[cfg(feature = "library")]
    library::CALENDAR,
    #[cfg(feature = "library")]
    cmath::MODULE,
    #[cfg(feature = "library")]
    library::FILEINPUT,
    #[cfg(feature = "library")]
    library::GETOPT,
    #[cfg(feature = "library")]
    library::OPTPARSE,
    #[cfg(feature = "library")]
    library::PPRINT,
    operator::MODULE,
    random::MODULE,
    secrets::MODULE,
    signal::MODULE,
    #[cfg(feature = "sqlite")]
    sqlite3::MODULE,
    statistics::MODULE,
    statistics::CORE,
    shutil::MODULE,
    #[cfg(feature = "archives")]
    tarfile::MODULE,
    tempfile::MODULE,
    term::MODULE,
    time::MODULE,
    #[cfg(feature = "formats")]
    toml::MODULE,
    #[cfg(feature = "formats")]
    tomllib::MODULE,
    subprocess::MODULE,
    unittest::MODULE,
    urllib_parse::MODULE,
    #[cfg(feature = "library")]
    unicodedata::MODULE,
    uuid::MODULE,
    xml_etree::MODULE,
    xml_etree::PATH_MODULE,
    #[cfg(feature = "formats")]
    yaml::MODULE,
    #[cfg(feature = "archives")]
    zipfile::MODULE,
];

pub fn names() -> impl Iterator<Item = &'static CStr> {
    MODULES.iter().map(|module| module.name)
}

pub fn register_all() {
    string_methods::register();
    bytes_methods::register();
    bytearray::register();
    builtin_methods::register();
    number_methods::register();
    reduce::register();
    register_modules(MODULES);
}

pub use os_error::strerror;
pub use py_api::pending_report;

pub fn flush_console() {
    let _ = stream::console::flush();
}

pub fn shutdown_all() {
    atexit::run_exitfuncs();
    py_api::close_generators();
    stream::flush_all();
    temporary::remove_all();
    #[cfg(feature = "interactive")]
    input::shutdown();
    term::shutdown();
}
