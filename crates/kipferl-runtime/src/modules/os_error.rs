//! `OSError`, its subclasses, and the conversion from operating system errors.
use std::ffi::{CStr, c_int};
use std::io;

use kipferl_pocketpy_sys as ffi;

use super::codec::CodecError;
use super::py_api::{
    Error, Kept, Obj, Py, PyResult, Raised, bind, builtin, callback, method, module, new_type,
    raise, raise_named, raise_object, type_error, type_object,
};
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
}

/// `SystemExit.code` is the first argument, or all of them as a tuple.
fn bind_exit_code() {
    let exit = predefined_type(ffi::py_PredefinedType_tp_SystemExit);
    super::py_api::property(exit, c"code", exit_code);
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

/// Descriptions where musl, which release builds link, differs from the glibc
/// text that `CPython` shows on Linux.
#[cfg(target_os = "linux")]
const GLIBC_MESSAGES: &[(c_int, &str)] = &[
    (libc::EIO, "Input/output error"),
    (libc::ECHILD, "No child processes"),
    (libc::ENOMEM, "Cannot allocate memory"),
    (libc::EBUSY, "Device or resource busy"),
    (libc::EXDEV, "Invalid cross-device link"),
    (libc::EMFILE, "Too many open files"),
    (libc::ENFILE, "Too many open files in system"),
    (libc::ENOTTY, "Inappropriate ioctl for device"),
    (libc::ESPIPE, "Illegal seek"),
    (libc::EDOM, "Numerical argument out of domain"),
    (libc::ERANGE, "Numerical result out of range"),
    (libc::ENAMETOOLONG, "File name too long"),
    (libc::ELOOP, "Too many levels of symbolic links"),
    (libc::ETIMEDOUT, "Connection timed out"),
    (libc::EADDRINUSE, "Address already in use"),
    (libc::EADDRNOTAVAIL, "Cannot assign requested address"),
    (libc::EHOSTUNREACH, "No route to host"),
    (libc::ENODATA, "No data available"),
];

/// The operating system's description of an error number.
pub fn strerror(errno: c_int) -> String {
    #[cfg(target_os = "linux")]
    if let Some((_, message)) = GLIBC_MESSAGES.iter().find(|(code, _)| *code == errno) {
        return (*message).to_owned();
    }
    let message = io::Error::from_raw_os_error(errno).to_string();
    let message = message
        .rsplit_once(" (os error")
        .map_or(message.as_str(), |(text, _)| text);
    if message.starts_with("No error information") || message.starts_with("Unknown error") {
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
