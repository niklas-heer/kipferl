//! Path arguments and the system calls that every file module shares.
use std::ffi::{CStr, CString, OsStr, c_int};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::codec::{self, Encoding, Errors};
use super::os_error::raise_errno;
use super::py_api::{Obj, Py, PyResult, Raised, collect, raise, type_error, value_error};
use super::stream;

/// A path given by a Python program, with the form it should be echoed in.
pub struct PathArgument {
    pub bytes: Vec<u8>,
    /// The `str` or `bytes` that `os.fspath` returns, for error messages.
    pub shown: Obj,
    /// Results use `bytes` when the program passed `bytes`.
    pub is_bytes: bool,
}

/// Text of a file name; undecodable bytes become lone surrogates.
pub fn decode_name(bytes: &[u8]) -> Vec<u8> {
    codec::decode(bytes, Encoding::Utf8, Errors::SurrogateEscape).unwrap_or_default()
}

/// Bytes of a file name, the inverse of `decode_name`.
pub fn encode_name(text: &[u8]) -> PyResult<Vec<u8>> {
    codec::encode(text, Encoding::Utf8, Errors::SurrogateEscape, false)
        .map_err(|error| super::os_error::raise_encode(&error, text))
}

/// `os.fspath`.
pub fn fspath(value: Obj) -> PyResult<Obj> {
    if value.is_str() || value.is_bytes() {
        return Ok(value);
    }
    let unsupported = |value: Obj| {
        type_error(&format!(
            "expected str, bytes or os.PathLike object, not {}",
            value.type_name()
        ))
    };
    let Some(method) = value.lookup(c"__fspath__")? else {
        return Err(unsupported(value));
    };
    let path = method.call(&[])?;
    if path.is_str() || path.is_bytes() {
        return Ok(path);
    }
    Err(type_error(&format!(
        "expected {}.__fspath__() to return str or bytes, not {}",
        value.type_name(),
        path.type_name()
    )))
}

pub fn path_argument(value: Obj) -> PyResult<PathArgument> {
    let shown = fspath(value)?;
    let (bytes, is_bytes) = match shown.str_bytes() {
        Some(text) => (encode_name(&text)?, false),
        None => (shown.bytes().unwrap_or_default(), true),
    };
    if bytes.contains(&0) {
        return Err(value_error("embedded null byte"));
    }
    Ok(PathArgument {
        bytes,
        shown,
        is_bytes,
    })
}

impl PathArgument {
    pub fn path(&self) -> &Path {
        Path::new(OsStr::from_bytes(&self.bytes))
    }

    pub fn c_string(&self) -> PyResult<CString> {
        CString::new(self.bytes.as_slice()).map_err(|_| value_error("embedded null byte"))
    }

    /// Raise `errno` with this path as the file name.
    pub fn error(&self, errno: c_int) -> Raised {
        raise_errno(errno, Some(self.shown.to_py()), None)
    }

    pub fn io_error(&self, error: &std::io::Error) -> Raised {
        self.error(error.raw_os_error().unwrap_or(libc::EIO))
    }

    /// Return `name` in the type of this argument.
    pub fn result(&self, name: &[u8]) -> Py {
        name_result(name, self.is_bytes)
    }
}

pub fn name_result(name: &[u8], as_bytes: bool) -> Py {
    if as_bytes {
        Py::Bytes(name.to_vec())
    } else {
        Py::Str(decode_name(name))
    }
}

/// `stat` or `lstat`.
pub fn status(path: &CStr, follow: bool, directory: c_int) -> Result<libc::stat, c_int> {
    let mut status = std::mem::MaybeUninit::<libc::stat>::uninit();
    let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
    // SAFETY: the path is NUL-terminated and `status` is writable; success
    // initializes all of it.
    unsafe {
        if libc::fstatat(directory, path.as_ptr(), status.as_mut_ptr(), flags) == 0 {
            Ok(status.assume_init())
        } else {
            Err(stream::last_error())
        }
    }
}

/// Make sure abandoned writes to `path` are on disk. See
/// `stream::is_unwritten`.
pub fn settle(path: &CStr) {
    if stream::has_unwritten()
        && let Ok(status) = status(path, true, libc::AT_FDCWD)
        && let Some(file) = file_identity(&status)
        && stream::is_unwritten(file)
    {
        collect();
    }
}

#[cfg_attr(
    target_os = "linux",
    expect(
        clippy::useless_conversion,
        reason = "Device numbers are 64-bit unsigned on Linux and 32-bit signed on macOS."
    )
)]
pub fn file_identity(status: &libc::stat) -> Option<(u64, u64)> {
    Some((u64::try_from(status.st_dev).ok()?, status.st_ino))
}

/// Convert an integer argument to C, as `CPython` reports overflow.
pub fn c_integer(value: Obj) -> PyResult<c_int> {
    let value = value.index()?;
    c_int::try_from(value).map_err(|_| {
        raise(
            super::py_api::Error::Overflow,
            if value > 0 {
                "signed integer is greater than maximum"
            } else {
                "signed integer is less than minimum"
            },
        )
    })
}

static UNIQUE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(super) fn unique_path(prefix: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let counter = UNIQUE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::path::PathBuf::from(format!("{prefix}{}-{stamp}-{counter}", std::process::id()))
}

pub(super) fn temporary_directory() -> std::path::PathBuf {
    std::env::var_os("TMPDIR")
        .filter(|value| !value.is_empty())
        .map_or_else(
            || std::path::PathBuf::from("/tmp"),
            std::path::PathBuf::from,
        )
}

pub(super) fn path_string(path: &Path) -> Option<String> {
    path.to_str().map(ToOwned::to_owned)
}
