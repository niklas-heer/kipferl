//! The names that Python 2 had for modules, classes and functions, which
//! `pickle` uses before protocol 3.

/// Module of Python 2, module of Python 3.
const MODULES: &[(&str, &str)] = &[
    ("__builtin__", "builtins"),
    ("copy_reg", "copyreg"),
    ("Queue", "queue"),
    ("SocketServer", "socketserver"),
    ("ConfigParser", "configparser"),
    ("repr", "reprlib"),
    ("thread", "_thread"),
    ("httplib", "http.client"),
    ("htmlentitydefs", "html.entities"),
    ("HTMLParser", "html.parser"),
    ("Cookie", "http.cookies"),
    ("cookielib", "http.cookiejar"),
    ("BaseHTTPServer", "http.server"),
    ("commands", "subprocess"),
    ("urlparse", "urllib.parse"),
    ("robotparser", "urllib.robotparser"),
    ("urllib2", "urllib.request"),
    ("anydbm", "dbm"),
    ("_abcoll", "collections.abc"),
];

/// The same for modules that have another name in the other direction.
const READ_MODULES: &[(&str, &str)] = &[
    ("cPickle", "pickle"),
    ("_elementtree", "xml.etree.ElementTree"),
    ("SimpleHTTPServer", "http.server"),
    ("CGIHTTPServer", "http.server"),
    ("UserDict", "collections"),
    ("UserList", "collections"),
    ("UserString", "collections"),
    ("whichdb", "dbm"),
    ("StringIO", "io"),
    ("cStringIO", "io"),
];

/// Module of Python 3, module of Python 2.
const WRITTEN_MODULES: &[(&str, &str)] = &[
    ("_bz2", "bz2"),
    ("_functools", "functools"),
    ("_pickle", "pickle"),
];

/// Module and name in Python 2, module and name in Python 3.
const NAMES: &[(&str, &str, &str, &str)] = &[
    ("__builtin__", "xrange", "builtins", "range"),
    ("__builtin__", "reduce", "functools", "reduce"),
    ("__builtin__", "intern", "sys", "intern"),
    ("__builtin__", "unichr", "builtins", "chr"),
    ("__builtin__", "unicode", "builtins", "str"),
    ("__builtin__", "long", "builtins", "int"),
    ("itertools", "izip", "builtins", "zip"),
    ("itertools", "imap", "builtins", "map"),
    ("itertools", "ifilter", "builtins", "filter"),
    ("itertools", "ifilterfalse", "itertools", "filterfalse"),
    ("itertools", "izip_longest", "itertools", "zip_longest"),
    ("UserDict", "IterableUserDict", "collections", "UserDict"),
    ("UserList", "UserList", "collections", "UserList"),
    ("UserString", "UserString", "collections", "UserString"),
    ("whichdb", "whichdb", "dbm", "whichdb"),
    ("_socket", "fromfd", "socket", "fromfd"),
    (
        "urllib",
        "ContentTooShortError",
        "urllib.error",
        "ContentTooShortError",
    ),
    ("urllib", "getproxies", "urllib.request", "getproxies"),
    ("urllib", "pathname2url", "urllib.request", "pathname2url"),
    ("urllib", "quote_plus", "urllib.parse", "quote_plus"),
    ("urllib", "quote", "urllib.parse", "quote"),
    ("urllib", "unquote_plus", "urllib.parse", "unquote_plus"),
    ("urllib", "unquote", "urllib.parse", "unquote"),
    ("urllib", "url2pathname", "urllib.request", "url2pathname"),
    ("urllib", "urlcleanup", "urllib.request", "urlcleanup"),
    ("urllib", "urlencode", "urllib.parse", "urlencode"),
    ("urllib", "urlopen", "urllib.request", "urlopen"),
    ("urllib", "urlretrieve", "urllib.request", "urlretrieve"),
    ("urllib2", "HTTPError", "urllib.error", "HTTPError"),
    ("urllib2", "URLError", "urllib.error", "URLError"),
];

/// Names that are only read.
const READ_NAMES: &[(&str, &str, &str, &str)] = &[
    ("__builtin__", "basestring", "builtins", "str"),
    ("UserDict", "UserDict", "collections", "UserDict"),
    ("socket", "_socketobject", "socket", "SocketType"),
];

/// The classes that were in the module `exceptions`.
const EXCEPTIONS: &[&str] = &[
    "ArithmeticError",
    "AssertionError",
    "AttributeError",
    "BaseException",
    "BufferError",
    "BytesWarning",
    "DeprecationWarning",
    "EOFError",
    "EnvironmentError",
    "Exception",
    "FloatingPointError",
    "FutureWarning",
    "GeneratorExit",
    "IOError",
    "ImportError",
    "ImportWarning",
    "IndentationError",
    "IndexError",
    "KeyError",
    "KeyboardInterrupt",
    "LookupError",
    "MemoryError",
    "NameError",
    "NotImplementedError",
    "OSError",
    "OverflowError",
    "PendingDeprecationWarning",
    "ReferenceError",
    "RuntimeError",
    "RuntimeWarning",
    "StopIteration",
    "SyntaxError",
    "SyntaxWarning",
    "SystemError",
    "SystemExit",
    "TabError",
    "TypeError",
    "UnboundLocalError",
    "UnicodeDecodeError",
    "UnicodeEncodeError",
    "UnicodeError",
    "UnicodeTranslateError",
    "UnicodeWarning",
    "UserWarning",
    "ValueError",
    "Warning",
    "ZeroDivisionError",
];

/// Newer classes, which are written as `OSError`.
const OS_ERRORS: &[&str] = &[
    "BrokenPipeError",
    "ChildProcessError",
    "ConnectionAbortedError",
    "ConnectionError",
    "ConnectionRefusedError",
    "ConnectionResetError",
    "FileExistsError",
    "FileNotFoundError",
    "InterruptedError",
    "IsADirectoryError",
    "NotADirectoryError",
    "PermissionError",
    "ProcessLookupError",
    "TimeoutError",
];

fn find<'a>(rows: &[&[(&'a str, &'a str)]], name: &str) -> Option<&'a str> {
    let mut rows = rows.iter().flat_map(|rows| rows.iter());
    rows.find(|(from, _)| *from == name).map(|(_, to)| *to)
}

/// Modules of `CPython` that this runtime has in one with another module. Files
/// have their names because the classes and functions in them say so.
const INNER_MODULES: &[(&str, &str)] = &[
    ("_bisect", "bisect"),
    ("_blake2", "hashlib"),
    ("_csv", "csv"),
    ("_elementtree", "xml.etree.ElementTree"),
    ("_functools", "functools"),
    ("_hashlib", "hashlib"),
    ("_heapq", "heapq"),
    ("_operator", "operator"),
    ("_pickle", "pickle"),
    ("_random", "random"),
    ("_signal", "signal"),
    ("_sqlite3", "sqlite3"),
    ("_stat", "stat"),
    ("_struct", "struct"),
    ("_warnings", "warnings"),
    ("genericpath", "posixpath"),
    ("tomllib._parser", "tomllib"),
    ("unittest.async_case", "unittest"),
    ("unittest.case", "unittest"),
    ("unittest.loader", "unittest"),
    ("unittest.main", "unittest"),
    ("unittest.result", "unittest"),
    ("unittest.runner", "unittest"),
    ("unittest.signals", "unittest"),
    ("unittest.suite", "unittest"),
    ("zoneinfo._common", "zoneinfo"),
    ("zoneinfo._tzpath", "zoneinfo"),
];

/// Modules of `CPython` that have only a part of their names here, and the
/// modules with the other names.
const OTHER_MODULES: &[(&str, &str)] = &[("_abc", "abc"), ("_io", "io"), ("posix", "os")];

/// Names of `CPython` that are elsewhere here.
const INNER_NAMES: &[(&str, &str, &str, &str)] = &[
    // The flags of `re` are plain integers here.
    ("re", "RegexFlag", "builtins", "int"),
    ("zlib", "crc32", "binascii", "crc32"),
    ("posix", "_path_normpath", "posixpath", "normpath"),
    ("_hashlib", "compare_digest", "hmac", "compare_digest"),
    ("_operator", "_compare_digest", "hmac", "compare_digest"),
];

/// The module to look in if `module` does not have a name.
pub fn other_module(module: &str) -> Option<&'static str> {
    find(&[OTHER_MODULES], module)
}

/// Where this runtime has a class or function that a file names.
pub fn to_this_runtime(module: &str, name: &str) -> (String, String) {
    let found = INNER_NAMES
        .iter()
        .find(|(from, old, ..)| *from == module && *old == name);
    if let Some((_, _, module, name)) = found {
        return ((*module).to_owned(), (*name).to_owned());
    }
    let name = if module == "_hashlib" {
        name.strip_prefix("openssl_").unwrap_or(name)
    } else {
        name
    };
    let module = find(&[INNER_MODULES], module).unwrap_or(module);
    (module.to_owned(), name.to_owned())
}

/// The name in Python 3 of something that Python 2 wrote.
pub fn to_python_3(module: &str, name: &str) -> (String, String) {
    let found = NAMES
        .iter()
        .chain(READ_NAMES)
        .find(|(old_module, old_name, ..)| *old_module == module && *old_name == name);
    if let Some((_, _, module, name)) = found {
        return ((*module).to_owned(), (*name).to_owned());
    }
    if module == "exceptions" && EXCEPTIONS.contains(&name) {
        return ("builtins".to_owned(), name.to_owned());
    }
    let module = find(&[MODULES, READ_MODULES], module).unwrap_or(module);
    (module.to_owned(), name.to_owned())
}

/// The name that Python 2 can read.
pub fn to_python_2(module: &str, name: &str) -> (String, String) {
    let found = NAMES
        .iter()
        .find(|(_, _, new_module, new_name)| *new_module == module && *new_name == name);
    if let Some((module, name, ..)) = found {
        return ((*module).to_owned(), (*name).to_owned());
    }
    if module == "builtins" {
        let old = if OS_ERRORS.contains(&name) {
            Some("OSError")
        } else if name == "ModuleNotFoundError" {
            Some("ImportError")
        } else {
            EXCEPTIONS.contains(&name).then_some(name)
        };
        if let Some(old) = old {
            return ("exceptions".to_owned(), old.to_owned());
        }
    }
    let renamed = MODULES
        .iter()
        .find(|(_, new)| *new == module)
        .map(|(old, _)| *old);
    let module = renamed
        .or_else(|| find(&[WRITTEN_MODULES], module))
        .unwrap_or(module);
    (module.to_owned(), name.to_owned())
}
