//! The less common system calls of the `os` module.
use std::ffi::{CStr, c_int};

use super::filesystem_core::{c_integer, path_argument};
use super::os::{identifier, number, plain};
use super::os_error::raise_errno;
use super::py_api::{Args, Error, Py, PyResult, bind, callback, raise, value_error};
use super::stream::{last_error, set_error};
use crate::native::Callback;

const FUNCTIONS: &[(&CStr, Callback)] = &[
    (c"pread(fd, length, offset)", read_at),
    (c"pwrite(fd, data, offset)", write_at),
    (c"lockf(fd, cmd, len)", lock_file),
    (c"fchown(fd, uid, gid)", change_descriptor_owner),
    (c"chroot(path)", change_root),
    (c"setuid(uid)", set_user),
    (c"seteuid(euid)", set_effective_user),
    (c"setreuid(ruid, euid)", set_users),
    (c"setgid(gid)", set_group),
    (c"setegid(egid)", set_effective_group),
    (c"setregid(rgid, egid)", set_groups),
    (c"getpriority(which, who)", priority),
    (c"setpriority(which, who, priority)", set_priority),
    (c"sched_yield()", yield_processor),
    (c"tcgetpgrp(fd)", foreground_group),
    (c"tcsetpgrp(fd, pgid)", set_foreground_group),
    (c"openpty()", open_terminal),
    (c"sysconf(name)", system_limit),
    (c"major(device)", device_major),
    (c"minor(device)", device_minor),
];

/// Names for `sysconf`.
const LIMITS: &[(&str, c_int)] = &[
    ("SC_ARG_MAX", libc::_SC_ARG_MAX),
    ("SC_CHILD_MAX", libc::_SC_CHILD_MAX),
    ("SC_CLK_TCK", libc::_SC_CLK_TCK),
    ("SC_HOST_NAME_MAX", libc::_SC_HOST_NAME_MAX),
    ("SC_LOGIN_NAME_MAX", libc::_SC_LOGIN_NAME_MAX),
    ("SC_NGROUPS_MAX", libc::_SC_NGROUPS_MAX),
    ("SC_NPROCESSORS_CONF", libc::_SC_NPROCESSORS_CONF),
    ("SC_NPROCESSORS_ONLN", libc::_SC_NPROCESSORS_ONLN),
    ("SC_OPEN_MAX", libc::_SC_OPEN_MAX),
    ("SC_PAGESIZE", libc::_SC_PAGESIZE),
    ("SC_PAGE_SIZE", libc::_SC_PAGESIZE),
    ("SC_PHYS_PAGES", libc::_SC_PHYS_PAGES),
    ("SC_IOV_MAX", libc::_SC_IOV_MAX),
    ("SC_LINE_MAX", libc::_SC_LINE_MAX),
    ("SC_STREAM_MAX", libc::_SC_STREAM_MAX),
    ("SC_TTY_NAME_MAX", libc::_SC_TTY_NAME_MAX),
    ("SC_SYMLOOP_MAX", libc::_SC_SYMLOOP_MAX),
    ("SC_RE_DUP_MAX", libc::_SC_RE_DUP_MAX),
    ("SC_VERSION", libc::_SC_VERSION),
    #[cfg(target_os = "linux")]
    ("SC_AVPHYS_PAGES", libc::_SC_AVPHYS_PAGES),
];

pub const CONSTANTS: &[(&CStr, c_int)] = &[
    (c"F_ULOCK", libc::F_ULOCK),
    (c"F_LOCK", libc::F_LOCK),
    (c"F_TLOCK", libc::F_TLOCK),
    (c"F_TEST", libc::F_TEST),
    (c"PRIO_PROCESS", 0),
    (c"PRIO_PGRP", 1),
    (c"PRIO_USER", 2),
    // musl adds O_PATH to its O_ACCMODE. Python programs expect the mask 3.
    (c"O_ACCMODE", libc::O_RDONLY | libc::O_WRONLY | libc::O_RDWR),
    (c"O_DSYNC", libc::O_DSYNC),
    (c"O_NDELAY", libc::O_NDELAY),
    (c"O_ASYNC", libc::O_ASYNC),
    (c"SEEK_DATA", libc::SEEK_DATA),
    (c"SEEK_HOLE", libc::SEEK_HOLE),
    #[cfg(target_os = "linux")]
    (c"O_DIRECT", libc::O_DIRECT),
    #[cfg(target_os = "linux")]
    (c"O_NOATIME", libc::O_NOATIME),
    #[cfg(target_os = "linux")]
    (c"O_PATH", libc::O_PATH),
    #[cfg(target_os = "linux")]
    (c"O_TMPFILE", libc::O_TMPFILE),
    #[cfg(target_os = "linux")]
    (c"O_RSYNC", libc::O_RSYNC),
    #[cfg(target_os = "linux")]
    (c"XATTR_CREATE", libc::XATTR_CREATE),
    #[cfg(target_os = "linux")]
    (c"XATTR_REPLACE", libc::XATTR_REPLACE),
];

/// Bind the calls of this file to the native `posix` module.
pub fn register(module: super::py_api::Obj) -> PyResult<()> {
    for (signature, function) in FUNCTIONS {
        bind(module, signature, *function);
    }
    #[cfg(target_os = "linux")]
    attributes::register(module);
    let names = LIMITS
        .iter()
        .map(|(name, value)| (Py::from(*name), number(*value)))
        .map(|(name, value)| Py::Tuple(vec![name, value]))
        .collect();
    module.set_dict(c"sysconf_table", &Py::List(names))
}

fn offset(arguments: &Args) -> PyResult<libc::off_t> {
    arguments.get(2)?.index()
}

callback!(read_at, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let size = usize::try_from(arguments.get(1)?.index()?)
        .map_err(|_| raise_errno(libc::EINVAL, None, None))?;
    let offset = offset(arguments)?;
    let mut data = Vec::new();
    data.try_reserve_exact(size)
        .map_err(|_| raise(Error::Memory, "the read is too large"))?;
    data.resize(size, 0);
    // SAFETY: `data` is writable for `size` bytes.
    let read = unsafe { libc::pread(descriptor, data.as_mut_ptr().cast(), size, offset) };
    data.truncate(usize::try_from(read).map_err(|_| raise_errno(last_error(), None, None))?);
    Ok(Py::Bytes(data))
});

callback!(write_at, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let data = arguments.get(1)?.bytes_like()?;
    let offset = offset(arguments)?;
    // SAFETY: `data` is readable for its length.
    let written = unsafe { libc::pwrite(descriptor, data.as_ptr().cast(), data.len(), offset) };
    if written < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    Ok(number(written))
});

callback!(lock_file, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let command = c_integer(arguments.get(1)?)?;
    let length = offset(arguments)?;
    // SAFETY: `lockf` only takes integers.
    plain(|| unsafe { libc::lockf(descriptor, command, length) })
});

callback!(change_descriptor_owner, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let (user, group) = (identifier(arguments, 1)?, identifier(arguments, 2)?);
    // SAFETY: `fchown` only takes integers.
    plain(|| unsafe { libc::fchown(descriptor, user, group) })
});

callback!(change_root, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    let name = path.c_string()?;
    // SAFETY: the path is NUL-terminated.
    if unsafe { libc::chroot(name.as_ptr()) } == 0 {
        Ok(Py::None)
    } else {
        Err(path.error(last_error()))
    }
});

macro_rules! identity {
    ($name:ident, $call:ident, one) => {
        callback!($name, |arguments| {
            let value = identifier(arguments, 0)?;
            // SAFETY: the call only takes integers.
            plain(|| unsafe { libc::$call(value) })
        });
    };
    ($name:ident, $call:ident, two) => {
        callback!($name, |arguments| {
            let (real, effective) = (identifier(arguments, 0)?, identifier(arguments, 1)?);
            // SAFETY: the call only takes integers.
            plain(|| unsafe { libc::$call(real, effective) })
        });
    };
}

identity!(set_user, setuid, one);
identity!(set_effective_user, seteuid, one);
identity!(set_users, setreuid, two);
identity!(set_group, setgid, one);
identity!(set_effective_group, setegid, one);
identity!(set_groups, setregid, two);

/// The kinds of `getpriority` have their own type in some C libraries.
fn priority_target<T: TryFrom<i64>>(arguments: &Args) -> PyResult<(T, libc::id_t)> {
    let invalid = || raise_errno(libc::EINVAL, None, None);
    let kind = T::try_from(arguments.get(0)?.index()?).map_err(|_| invalid())?;
    let who = libc::id_t::try_from(arguments.get(1)?.index()?).map_err(|_| invalid())?;
    Ok((kind, who))
}

callback!(priority, |arguments| {
    let (kind, who) = priority_target(arguments)?;
    // -1 is a valid priority, so only `errno` tells an error.
    set_error(0);
    // SAFETY: `getpriority` only takes integers.
    let value = unsafe { libc::getpriority(kind, who) };
    match last_error() {
        errno if value == -1 && errno != 0 => Err(raise_errno(errno, None, None)),
        _ => Ok(number(value)),
    }
});

callback!(set_priority, |arguments| {
    let (kind, who) = priority_target(arguments)?;
    let value = c_integer(arguments.get(2)?)?;
    // SAFETY: `setpriority` only takes integers.
    plain(|| unsafe { libc::setpriority(kind, who, value) })
});

callback!(yield_processor, |_| {
    // SAFETY: `sched_yield` takes nothing.
    plain(|| unsafe { libc::sched_yield() })
});

callback!(foreground_group, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    // SAFETY: `tcgetpgrp` only takes an integer.
    let group = unsafe { libc::tcgetpgrp(descriptor) };
    if group < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    Ok(number(group))
});

callback!(set_foreground_group, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let group = c_integer(arguments.get(1)?)?;
    // SAFETY: `tcsetpgrp` only takes integers.
    plain(|| unsafe { libc::tcsetpgrp(descriptor, group) })
});

callback!(open_terminal, |_| {
    let (mut leader, mut follower) = (0, 0);
    // SAFETY: both descriptors are writable, and null asks for defaults.
    let result = unsafe {
        libc::openpty(
            &raw mut leader,
            &raw mut follower,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if result != 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    for descriptor in [leader, follower] {
        // SAFETY: `fcntl` with F_SETFD only takes integers.
        unsafe { libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    Ok(Py::Tuple(vec![number(leader), number(follower)]))
});

callback!(system_limit, |arguments| {
    let name = arguments.get(0)?;
    let limit = match name.string() {
        Some(name) => LIMITS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value)| *value)
            .ok_or_else(|| value_error("unrecognized configuration name"))?,
        None => c_integer(name)?,
    };
    set_error(0);
    // SAFETY: `sysconf` only takes an integer.
    let value = unsafe { libc::sysconf(limit) };
    match last_error() {
        errno if value == -1 && errno != 0 => Err(raise_errno(errno, None, None)),
        _ => Ok(number(value)),
    }
});

fn device(arguments: &Args) -> PyResult<libc::dev_t> {
    libc::dev_t::try_from(arguments.get(0)?.index()?)
        .map_err(|_| raise(Error::Overflow, "device number is out of range"))
}

callback!(device_major, |arguments| Ok(number(libc::major(device(
    arguments
)?))));

callback!(device_minor, |arguments| Ok(number(libc::minor(device(
    arguments
)?))));

/// Extended attributes, which `CPython` offers on Linux only.
#[cfg(target_os = "linux")]
mod attributes {
    use std::ffi::CString;

    use super::{CStr, Py, PyResult, bind, callback, last_error, path_argument};
    use crate::modules::filesystem_core::{PathArgument, name_result};
    use crate::modules::py_api::{Args, Obj};

    pub fn register(module: Obj) {
        bind(module, c"listxattr(path=None, follow_symlinks=True)", list);
        bind(
            module,
            c"getxattr(path, attribute, follow_symlinks=True)",
            get,
        );
        bind(
            module,
            c"setxattr(path, attribute, value, flags=0, follow_symlinks=True)",
            set,
        );
        bind(
            module,
            c"removexattr(path, attribute, follow_symlinks=True)",
            remove,
        );
    }

    /// Read a value of unknown size.
    fn grow(
        path: &PathArgument,
        mut read: impl FnMut(*mut u8, usize) -> isize,
    ) -> PyResult<Vec<u8>> {
        let mut size = 256_usize;
        loop {
            let mut buffer = vec![0_u8; size];
            if let Ok(length) = usize::try_from(read(buffer.as_mut_ptr(), size)) {
                buffer.truncate(length);
                return Ok(buffer);
            }
            if last_error() != libc::ERANGE || size > 1 << 20 {
                return Err(path.error(last_error()));
            }
            size = size.saturating_mul(4);
        }
    }

    fn names(arguments: &Args) -> PyResult<(PathArgument, CString, CString)> {
        let path = path_argument(arguments.get(0)?)?;
        let name = path.c_string()?;
        let attribute = path_argument(arguments.get(1)?)?.c_string()?;
        Ok((path, name, attribute))
    }

    callback!(list, |arguments| {
        let path = path_argument(
            arguments
                .some(0)
                .map_or_else(|| super::super::py_containers::new_text(b".".to_vec()), Ok)?,
        )?;
        let name = path.c_string()?;
        let follow = arguments.get(1)?.truthy()?;
        let data = grow(&path, |buffer, size| {
            // SAFETY: the path is NUL-terminated and `buffer` holds `size` bytes.
            unsafe {
                if follow {
                    libc::listxattr(name.as_ptr(), buffer.cast(), size)
                } else {
                    libc::llistxattr(name.as_ptr(), buffer.cast(), size)
                }
            }
        })?;
        Ok(Py::List(
            data.split_inclusive(|byte| *byte == 0)
                .filter_map(|name| CStr::from_bytes_with_nul(name).ok())
                .map(|name| name_result(name.to_bytes(), false))
                .collect(),
        ))
    });

    callback!(get, |arguments| {
        let (path, name, attribute) = names(arguments)?;
        let follow = arguments.get(2)?.truthy()?;
        grow(&path, |buffer, size| {
            // SAFETY: both names are NUL-terminated and `buffer` holds `size`
            // bytes.
            unsafe {
                if follow {
                    libc::getxattr(name.as_ptr(), attribute.as_ptr(), buffer.cast(), size)
                } else {
                    libc::lgetxattr(name.as_ptr(), attribute.as_ptr(), buffer.cast(), size)
                }
            }
        })
        .map(Py::Bytes)
    });

    callback!(set, |arguments| {
        let (path, name, attribute) = names(arguments)?;
        let value = arguments.get(2)?.bytes_like()?;
        let flags = super::c_integer(arguments.get(3)?)?;
        let data = value.as_ptr().cast();
        // SAFETY: both names are NUL-terminated, and `data` is readable for the
        // length of `value`.
        let result = unsafe {
            if arguments.get(4)?.truthy()? {
                libc::setxattr(name.as_ptr(), attribute.as_ptr(), data, value.len(), flags)
            } else {
                libc::lsetxattr(name.as_ptr(), attribute.as_ptr(), data, value.len(), flags)
            }
        };
        if result == 0 {
            Ok(Py::None)
        } else {
            Err(path.error(last_error()))
        }
    });

    callback!(remove, |arguments| {
        let (path, name, attribute) = names(arguments)?;
        // SAFETY: both names are NUL-terminated.
        let result = unsafe {
            if arguments.get(2)?.truthy()? {
                libc::removexattr(name.as_ptr(), attribute.as_ptr())
            } else {
                libc::lremovexattr(name.as_ptr(), attribute.as_ptr())
            }
        };
        if result == 0 {
            Ok(Py::None)
        } else {
            Err(path.error(last_error()))
        }
    });
}
