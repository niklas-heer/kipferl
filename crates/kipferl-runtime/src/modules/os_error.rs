//! `OSError`, its subclasses, and the conversion from operating system errors.
use std::ffi::{CStr, c_int};
use std::io;

use kipferl_pocketpy_sys as ffi;

use super::codec::CodecError;
use super::py_api::{
    Error, Kept, Obj, Py, PyResult, Raised, bind, builtin, callback, method, module, new_type,
    property, raise, raise_named, raise_object, type_error, type_object,
};
use super::py_containers::append;
use super::text_methods::arity;
use crate::native::predefined_type;

/// Subclasses that the engine lacks, with their base class.
const SUBCLASSES: &[(&CStr, &CStr)] = &[
    (c"BlockingIOError", c"OSError"),
    (c"ChildProcessError", c"OSError"),
    (c"ConnectionError", c"OSError"),
    (c"BrokenPipeError", c"ConnectionError"),
    (c"ConnectionAbortedError", c"ConnectionError"),
    (c"ConnectionRefusedError", c"ConnectionError"),
    (c"ConnectionResetError", c"ConnectionError"),
    (c"FileExistsError", c"OSError"),
    (c"FileNotFoundError", c"OSError"),
    (c"InterruptedError", c"OSError"),
    (c"IsADirectoryError", c"OSError"),
    (c"NotADirectoryError", c"OSError"),
    (c"ProcessLookupError", c"OSError"),
];

/// The class that `CPython` picks for an error number.
const fn subclass(errno: c_int) -> Option<&'static CStr> {
    Some(match errno {
        libc::EAGAIN | libc::EALREADY | libc::EINPROGRESS => c"BlockingIOError",
        libc::EPIPE | libc::ESHUTDOWN => c"BrokenPipeError",
        libc::ECHILD => c"ChildProcessError",
        libc::ECONNABORTED => c"ConnectionAbortedError",
        libc::ECONNREFUSED => c"ConnectionRefusedError",
        libc::ECONNRESET => c"ConnectionResetError",
        libc::EEXIST => c"FileExistsError",
        libc::ENOENT => c"FileNotFoundError",
        libc::EISDIR => c"IsADirectoryError",
        libc::ENOTDIR => c"NotADirectoryError",
        libc::EINTR => c"InterruptedError",
        libc::EACCES | libc::EPERM => c"PermissionError",
        libc::ESRCH => c"ProcessLookupError",
        libc::ETIMEDOUT => c"TimeoutError",
        _ => return None,
    })
}

fn os_error_type() -> ffi::py_Type {
    predefined_type(ffi::py_PredefinedType_tp_OSError)
}

/// Install the class hierarchy. Classes that already exist stay as they are.
pub fn register() {
    let Some(builtins) = module(c"builtins") else {
        return;
    };
    for (name, base) in SUBCLASSES {
        if builtins.dict_attribute(name).is_none()
            && let Some(base) = builtin(base).and_then(|base| base.as_type())
        {
            new_type(builtins, name, base, None);
        }
    }
    let class = type_object(os_error_type());
    for alias in [c"IOError", c"EnvironmentError"] {
        let _ = builtins.set_dict(alias, &class.to_py());
    }
    for field in [c"errno", c"strerror", c"filename", c"filename2"] {
        let _ = class.set_dict(field, &Py::None);
    }
    bind(class, c"__new__(cls, *args, **kwargs)", new_error);
    method(os_error_type(), c"__init__", initialize);
    method(os_error_type(), c"__str__", describe);
    bind_exit_code();
    let base = predefined_type(ffi::py_PredefinedType_tp_BaseException);
    method(base, c"add_note", add_note);
    method(base, c"with_traceback", with_traceback);
    let import = predefined_type(ffi::py_PredefinedType_tp_ImportError);
    let class = type_object(import);
    bind(class, c"__new__(cls, *args, **kwargs)", new_import_error);
    bind(
        class,
        c"__init__(self, *args, name=None, path=None)",
        import_error,
    );
    property(import, c"msg", import_message);
}

// Add a line that the traceback shows below the exception.
callback!(add_note, |arguments| {
    arity(arguments, "add_note", 1, 1)?;
    let (exception, note) = (arguments.get(0)?, arguments.get(1)?);
    if !note.is_str() {
        return Err(type_error(&format!(
            "note must be a str, not '{}'",
            note.type_name()
        )));
    }
    match exception.lookup(c"__notes__")? {
        None => exception.set_dict(c"__notes__", &Py::List(vec![note.to_py()]))?,
        Some(notes) if notes.is(ffi::py_PredefinedType_tp_list) => append(&notes, &note),
        Some(_) => {
            return Err(type_error("Cannot add note: __notes__ is not a list"));
        }
    }
    Ok(Py::None)
});

// Kipferl has no traceback objects, so `None` is the only possible argument.
callback!(with_traceback, |arguments| {
    arity(arguments, "with_traceback", 1, 1)?;
    if !arguments.get(1)?.is_none() {
        return Err(type_error("__traceback__ must be a traceback or None"));
    }
    arguments.get(0).map(Obj::to_py)
});

callback!(new_import_error, |arguments| {
    let class = arguments.get(0)?;
    base_method(c"__new__")?
        .call(&[class.to_py()])
        .map(Obj::to_py)
});

callback!(import_error, |arguments| {
    let exception = arguments.get(0)?;
    let given = arguments.get(1)?.sequence().unwrap_or_default();
    let mut stored = vec![exception.to_py()];
    stored.extend(given.iter().map(|value| value.to_py()));
    base_method(c"__init__")?.call(&stored)?;
    let mut name = arguments.get(2)?.to_py();
    if let (Py::Obj(value), [message]) = (&name, given.as_slice())
        && value.is_none()
        && let Some(found) = message.string().as_deref().and_then(missing_module)
    {
        name = Py::from(found);
    }
    exception.set_dict(c"name", &name)?;
    exception.set_dict(c"path", &arguments.get(3)?.to_py())?;
    Ok(Py::None)
});

/// The engine reports a missing module with this text only.
fn missing_module(message: &str) -> Option<&str> {
    let (name, _) = message
        .strip_prefix("No module named '")?
        .split_once('\'')?;
    Some(name)
}

callback!(import_message, |arguments| {
    let given = arguments.get(0)?.attribute(c"args")?.sequence();
    Ok(match given.as_deref() {
        Some([only]) => only.to_py(),
        _ => Py::None,
    })
});

/// `SystemExit.code` is the first argument, or all of them as a tuple.
fn bind_exit_code() {
    let exit = predefined_type(ffi::py_PredefinedType_tp_SystemExit);
    property(exit, c"code", exit_code);
}

callback!(exit_code, |arguments| {
    let value = arguments.get(0)?.attribute(c"args")?;
    Ok(match value.sequence().as_deref() {
        None | Some([]) => Py::None,
        Some([only]) => only.to_py(),
        Some(_) => value.to_py(),
    })
});

fn base_method(name: &CStr) -> PyResult<Obj> {
    type_object(predefined_type(ffi::py_PredefinedType_tp_BaseException)).attribute(name)
}

/// Whether instances of `class` go through the `__init__` below.
fn has_own_initializer(class: Obj) -> PyResult<bool> {
    let standard = Kept::new(type_object(os_error_type()).attribute(c"__init__")?);
    let own = Kept::new(class.attribute(c"__init__")?);
    Ok(!own.get().value().is_identical(standard.get().value()))
}

callback!(new_error, |arguments| {
    let class = arguments.get(0)?;
    if arguments.get(2)?.truthy()? && !has_own_initializer(class)? {
        let name = class
            .attribute(c"__name__")?
            .str_bytes()
            .unwrap_or_default();
        return Err(type_error(&format!(
            "{}() takes no keyword arguments",
            String::from_utf8_lossy(&name)
        )));
    }
    let given = arguments.get(1)?.sequence().unwrap_or_default();
    let mapped = if class.as_type() == Some(os_error_type())
        && (2..=5).contains(&given.len())
        && let Some(errno) = given.first().and_then(|value| value.value().integer())
        && let Some(name) = c_int::try_from(errno).ok().and_then(subclass)
    {
        builtin(name).unwrap_or(class)
    } else {
        class
    };
    let created = Kept::new(base_method(c"__new__")?.call(&[mapped.to_py()])?);
    let created = &created;
    if mapped.as_type() != class.as_type() {
        // The engine only calls `__init__` for instances of the called class.
        fill(created.get(), &given)?;
    }
    Ok(created.get().to_py())
});

callback!(initialize, |arguments| {
    let given: Vec<Obj> = (1..arguments.len())
        .filter_map(|index| arguments.optional(index))
        .collect();
    fill(arguments.get(0)?, &given)?;
    Ok(Py::None)
});

/// Store `OSError(errno, strerror, filename, winerror, filename2)`.
fn fill(exception: Obj, given: &[Obj]) -> PyResult<()> {
    let structured = (2..=5).contains(&given.len());
    let mut stored = vec![exception.to_py()];
    let kept = if structured && given.len() > 2 {
        2
    } else {
        given.len()
    };
    stored.extend(given.iter().take(kept).map(|value| value.to_py()));
    if structured {
        let fields = [
            (c"errno", 0),
            (c"strerror", 1),
            (c"filename", 2),
            (c"filename2", 4),
        ];
        for (name, index) in fields {
            if let Some(value) = given.get(index) {
                exception.set_dict(name, &value.to_py())?;
            }
        }
    }
    base_method(c"__init__")?.call(&stored)?;
    Ok(())
}

callback!(describe, |arguments| {
    let exception = arguments.get(0)?;
    // The stored fields, even when a subclass computes other ones. Their own
    // `__str__` may replace them, so they need roots.
    let field = |name| {
        exception
            .dict_attribute(name)
            .filter(|value| !value.is_none())
            .map(Kept::new)
    };
    let errno = field(c"errno");
    let reason = field(c"strerror");
    if errno.is_none() && reason.is_none() {
        return Ok(base_method(c"__str__")?.call(&[exception.to_py()])?.to_py());
    }
    let text = |value: Option<&Kept>| {
        value.map_or_else(
            || Ok(b"None".to_vec()),
            |value| {
                let text = value.get().str()?;
                Ok(text.str_bytes().unwrap_or_default())
            },
        )
    };
    let quoted = |value: &Kept| {
        value
            .get()
            .repr()
            .map(|text| text.str_bytes().unwrap_or_default())
    };
    let mut message = b"[Errno ".to_vec();
    message.extend(text(errno.as_ref())?);
    message.extend_from_slice(b"] ");
    message.extend(text(reason.as_ref())?);
    if let Some(filename) = field(c"filename") {
        message.extend_from_slice(b": ");
        message.extend(quoted(&filename)?);
        if let Some(second) = field(c"filename2") {
            message.extend_from_slice(b" -> ");
            message.extend(quoted(&second)?);
        }
    }
    Ok(Py::Str(message))
});

/// The text of glibc for each error number of Linux, which `CPython` shows. Release builds link musl,
/// whose texts are different for most numbers. Linux does not use 41 and 58. The numbers are those of
/// `asm-generic/errno.h`, which x86-64 and ARM64 use.
#[cfg(target_os = "linux")]
const LINUX_MESSAGES: [&str; 134] = [
    "Success",
    "Operation not permitted",
    "No such file or directory",
    "No such process",
    "Interrupted system call",
    "Input/output error",
    "No such device or address",
    "Argument list too long",
    "Exec format error",
    "Bad file descriptor",
    "No child processes",
    "Resource temporarily unavailable",
    "Cannot allocate memory",
    "Permission denied",
    "Bad address",
    "Block device required",
    "Device or resource busy",
    "File exists",
    "Invalid cross-device link",
    "No such device",
    "Not a directory",
    "Is a directory",
    "Invalid argument",
    "Too many open files in system",
    "Too many open files",
    "Inappropriate ioctl for device",
    "Text file busy",
    "File too large",
    "No space left on device",
    "Illegal seek",
    "Read-only file system",
    "Too many links",
    "Broken pipe",
    "Numerical argument out of domain",
    "Numerical result out of range",
    "Resource deadlock avoided",
    "File name too long",
    "No locks available",
    "Function not implemented",
    "Directory not empty",
    "Too many levels of symbolic links",
    "",
    "No message of desired type",
    "Identifier removed",
    "Channel number out of range",
    "Level 2 not synchronized",
    "Level 3 halted",
    "Level 3 reset",
    "Link number out of range",
    "Protocol driver not attached",
    "No CSI structure available",
    "Level 2 halted",
    "Invalid exchange",
    "Invalid request descriptor",
    "Exchange full",
    "No anode",
    "Invalid request code",
    "Invalid slot",
    "",
    "Bad font file format",
    "Device not a stream",
    "No data available",
    "Timer expired",
    "Out of streams resources",
    "Machine is not on the network",
    "Package not installed",
    "Object is remote",
    "Link has been severed",
    "Advertise error",
    "Srmount error",
    "Communication error on send",
    "Protocol error",
    "Multihop attempted",
    "RFS specific error",
    "Bad message",
    "Value too large for defined data type",
    "Name not unique on network",
    "File descriptor in bad state",
    "Remote address changed",
    "Can not access a needed shared library",
    "Accessing a corrupted shared library",
    ".lib section in a.out corrupted",
    "Attempting to link in too many shared libraries",
    "Cannot exec a shared library directly",
    "Invalid or incomplete multibyte or wide character",
    "Interrupted system call should be restarted",
    "Streams pipe error",
    "Too many users",
    "Socket operation on non-socket",
    "Destination address required",
    "Message too long",
    "Protocol wrong type for socket",
    "Protocol not available",
    "Protocol not supported",
    "Socket type not supported",
    "Operation not supported",
    "Protocol family not supported",
    "Address family not supported by protocol",
    "Address already in use",
    "Cannot assign requested address",
    "Network is down",
    "Network is unreachable",
    "Network dropped connection on reset",
    "Software caused connection abort",
    "Connection reset by peer",
    "No buffer space available",
    "Transport endpoint is already connected",
    "Transport endpoint is not connected",
    "Cannot send after transport endpoint shutdown",
    "Too many references: cannot splice",
    "Connection timed out",
    "Connection refused",
    "Host is down",
    "No route to host",
    "Operation already in progress",
    "Operation now in progress",
    "Stale file handle",
    "Structure needs cleaning",
    "Not a XENIX named type file",
    "No XENIX semaphores available",
    "Is a named type file",
    "Remote I/O error",
    "Disk quota exceeded",
    "No medium found",
    "Wrong medium type",
    "Operation canceled",
    "Required key not available",
    "Key has expired",
    "Key has been revoked",
    "Key was rejected by service",
    "Owner died",
    "State not recoverable",
    "Operation not possible due to RF-kill",
    "Memory page has hardware error",
];

/// The operating system's description of an error number.
#[cfg(target_os = "linux")]
pub fn strerror(errno: c_int) -> String {
    usize::try_from(errno)
        .ok()
        .and_then(|index| LINUX_MESSAGES.get(index))
        .filter(|message| !message.is_empty())
        .map_or_else(
            || format!("Unknown error {errno}"),
            |message| (*message).to_owned(),
        )
}

/// The operating system's description of an error number.
#[cfg(not(target_os = "linux"))]
pub fn strerror(errno: c_int) -> String {
    let message = io::Error::from_raw_os_error(errno).to_string();
    let message = message
        .rsplit_once(" (os error")
        .map_or(message.as_str(), |(text, _)| text);
    if message.starts_with("Unknown error") {
        return format!("Unknown error {errno}");
    }
    message.to_owned()
}

/// Raise the `OSError` subclass for `errno`, naming the affected paths.
pub fn raise_errno(errno: c_int, filename: Option<Py>, second: Option<Py>) -> Raised {
    let mut fields = vec![Py::Int(i64::from(errno)), Py::from(strerror(errno))];
    if let Some(filename) = filename {
        fields.push(filename);
        if let Some(second) = second {
            fields.push(Py::None);
            fields.push(second);
        }
    }
    match type_object(os_error_type()).call(&fields) {
        Ok(exception) => raise_object(exception),
        Err(raised) => raised,
    }
}

/// Raise for a failed standard library call.
pub fn raise_io(error: &io::Error, filename: Option<Py>) -> Raised {
    error.raw_os_error().map_or_else(
        || {
            if error.kind() == io::ErrorKind::InvalidInput {
                raise(Error::Value, "embedded null byte")
            } else {
                raise_named(c"OSError", &[Py::from(error.to_string())])
            }
        },
        |errno| raise_errno(errno, filename, None),
    )
}

/// Raise `io.UnsupportedOperation`.
pub fn raise_unsupported(message: &str) -> Raised {
    let class = module(c"_io").and_then(|io| io.dict_attribute(c"UnsupportedOperation"));
    match class.map(|class| class.call(&[Py::from(message)])) {
        Some(Ok(exception)) => raise_object(exception),
        Some(Err(raised)) => raised,
        None => raise(Error::Value, message),
    }
}

/// Raise `UnicodeDecodeError` for `input`.
pub fn raise_decode(error: &CodecError, input: Vec<u8>) -> Raised {
    let detail = match input.get(error.start) {
        Some(byte) if error.end.saturating_sub(error.start) == 1 => {
            format!("byte 0x{byte:02x} in position {}", error.start)
        }
        _ => format!("bytes in position {}-{}", error.start, last(error)),
    };
    raise_unicode(
        c"UnicodeDecodeError",
        "decode",
        error,
        &Py::Bytes(input),
        &detail,
    )
}

/// Raise `UnicodeEncodeError` for `input`.
pub fn raise_encode(error: &CodecError, input: &[u8]) -> Raised {
    let detail = if error.end.saturating_sub(error.start) == 1 {
        let value = super::codec::code_points(input)
            .nth(error.start)
            .unwrap_or(0);
        let shown = match value {
            0..=0xFF => format!("\\x{value:02x}"),
            0x100..=0xFFFF => format!("\\u{value:04x}"),
            _ => format!("\\U{value:08x}"),
        };
        format!("character '{shown}' in position {}", error.start)
    } else {
        format!("characters in position {}-{}", error.start, last(error))
    };
    raise_unicode(
        c"UnicodeEncodeError",
        "encode",
        error,
        &Py::Str(input.to_vec()),
        &detail,
    )
}

const fn last(error: &CodecError) -> usize {
    error.end.saturating_sub(1)
}

fn raise_unicode(
    class: &'static CStr,
    verb: &str,
    error: &CodecError,
    input: &Py,
    detail: &str,
) -> Raised {
    let position = |value| Py::Int(i64::try_from(value).unwrap_or(i64::MAX));
    let message = format!(
        "'{}' codec can't {verb} {detail}: {}",
        error.encoding, error.reason
    );
    let built = builtin(class)
        .ok_or(Raised)
        .and_then(|class| class.call(&[Py::from(message.as_str())]))
        .and_then(|exception| {
            exception.set_dict(c"encoding", &Py::from(error.encoding))?;
            exception.set_dict(c"object", input)?;
            exception.set_dict(c"start", &position(error.start))?;
            exception.set_dict(c"end", &position(error.end))?;
            exception.set_dict(c"reason", &Py::from(error.reason))?;
            Ok(exception)
        });
    built.map_or_else(|_| raise(Error::Value, &message), raise_object)
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use std::io;

    /// The system's own text, which this build gets from glibc.
    fn glibc(errno: i32) -> String {
        let message = io::Error::from_raw_os_error(errno).to_string();
        message
            .rsplit_once(" (os error")
            .map_or(message.as_str(), |(text, _)| text)
            .to_owned()
    }

    #[test]
    fn texts_are_those_of_glibc() {
        for errno in (-1..134).chain([9999]) {
            assert_eq!(super::strerror(errno), glibc(errno));
        }
    }
}
