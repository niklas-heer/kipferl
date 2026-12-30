//! `posix`, the system calls behind the `os` module.
use std::ffi::{CStr, CString, c_int, c_uint};
use std::mem::MaybeUninit;

use super::file_types::open_descriptor;
use super::filesystem_core::{
    PathArgument, c_integer, decode_name, encode_name, name_result, path_argument, settle, status,
};
use super::os_error::{raise_errno, strerror};
use super::py_api::{
    Args, Error, Obj, Py, PyResult, Raised, bind, callback, collect, import, module, new_object,
    raise, run_python_asset, type_error, value_error,
};
use super::stream::{
    Fail, file_status, flush_all, has_unwritten, last_error, read_descriptor, set_error,
    write_descriptor,
};
use super::{os_calls, os_path, signal};
use crate::native::{Callback, NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"os",
    kind: NativeModuleKind::Extend,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

/// The native half of `os`.
pub(super) const CORE: NativeModule = NativeModule {
    name: c"posix",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize_core),
};

pub(super) const STAT: NativeModule = NativeModule {
    name: c"stat",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize_stat),
};

const FUNCTIONS: &[(&CStr, Callback)] = &[
    (c"stat(path, dir_fd=None, follow_symlinks=True)", stat),
    (c"lstat(path, dir_fd=None)", link_stat),
    (c"fstat(fd)", descriptor_stat),
    (c"statvfs(path)", file_system),
    (c"listdir(path=None)", list_directory),
    (c"scan(path=None)", scan_directory),
    (c"mkdir(path, mode=511, dir_fd=None)", make_directory),
    (c"rmdir(path, dir_fd=None)", remove_directory),
    (c"unlink(path, dir_fd=None)", unlink),
    (c"remove(path, dir_fd=None)", unlink),
    (
        c"rename(src, dst, src_dir_fd=None, dst_dir_fd=None)",
        rename,
    ),
    (
        c"replace(src, dst, src_dir_fd=None, dst_dir_fd=None)",
        rename,
    ),
    (
        c"link(src, dst, src_dir_fd=None, dst_dir_fd=None, follow_symlinks=True)",
        link,
    ),
    (
        c"symlink(src, dst, target_is_directory=False, dir_fd=None)",
        symlink,
    ),
    (c"readlink(path, dir_fd=None)", readlink),
    (
        c"chmod(path, mode, dir_fd=None, follow_symlinks=True)",
        change_mode,
    ),
    (c"fchmod(fd, mode)", change_descriptor_mode),
    (
        c"chown(path, uid, gid, dir_fd=None, follow_symlinks=True)",
        change_owner,
    ),
    (c"lchown(path, uid, gid)", change_link_owner),
    (
        c"utime(path, times=None, ns=None, dir_fd=None, follow_symlinks=True)",
        set_times,
    ),
    (
        c"access(path, mode, dir_fd=None, effective_ids=False, follow_symlinks=True)",
        access,
    ),
    (c"truncate(path, length)", truncate),
    (c"ftruncate(fd, length)", truncate_descriptor),
    (c"mkfifo(path, mode=438)", make_fifo),
    (c"mknod(path, mode=384, device=0)", make_node),
    (c"makedev(major, minor, /)", make_device),
    (c"major(device, /)", device_major),
    (c"minor(device, /)", device_minor),
    (c"open(path, flags, mode=511, dir_fd=None)", open),
    (c"close(fd)", close),
    (c"closerange(fd_low, fd_high)", close_range),
    (c"read(fd, length)", read),
    (c"write(fd, data)", write),
    (c"lseek(fd, position, whence)", seek),
    (c"dup(fd)", duplicate),
    (c"dup2(fd, fd2, inheritable=True)", duplicate_to),
    (c"pipe()", pipe),
    (c"isatty(fd)", is_terminal),
    (c"ttyname(fd)", terminal_name),
    (c"fsync(fd)", synchronize),
    (c"fdatasync(fd)", synchronize),
    (c"sync()", synchronize_all),
    (c"get_inheritable(fd)", is_inheritable),
    (c"set_inheritable(fd, inheritable)", set_inheritable),
    (c"set_blocking(fd, blocking)", set_blocking),
    (c"get_blocking(fd)", is_blocking),
    (c"getcwd()", current_directory),
    (c"getcwdb()", current_directory_bytes),
    (c"chdir(path)", change_directory),
    (c"fchdir(fd)", change_directory),
    (c"getpid()", process),
    (c"getppid()", parent_process),
    (c"getuid()", user),
    (c"geteuid()", effective_user),
    (c"getgid()", group),
    (c"getegid()", effective_group),
    (c"getgroups()", groups),
    (c"getlogin()", login),
    (c"getpgid(pid)", process_group_of),
    (c"getpgrp()", process_group),
    (c"setpgid(pid, pgrp)", set_process_group),
    (c"setsid()", start_session),
    (c"getsid(pid)", session),
    (c"kill(pid, signal)", kill),
    (c"killpg(pgid, signal)", kill_group),
    (c"nice(increment)", nice),
    (c"umask(mask)", mask),
    (c"uname()", system_name),
    (c"cpu_count()", processors),
    (c"usable_cpu_count()", usable_processors),
    (c"getloadavg()", load),
    (c"urandom(size)", random),
    (c"times()", times),
    (c"get_terminal_size(fd=1)", terminal_size),
    (c"system(command)", system),
    (c"_exit(status)", leave),
    (c"abort()", abort),
    (c"waitpid(pid, options)", wait_process),
    (c"fork()", fork),
    (c"execv(path, argv)", execute),
    (c"execve(path, argv, env)", execute),
    (c"strerror(code)", describe),
    (c"putenv(name, value)", set_variable),
    (c"unsetenv(name)", unset_variable),
    (c"environment()", environment),
    (c"home_directory(user=None)", home),
    (c"fsencode(filename)", encode),
    (c"fsdecode(filename)", decode),
];

const CONSTANTS: &[(&CStr, c_int)] = &[
    (c"F_OK", libc::F_OK),
    (c"R_OK", libc::R_OK),
    (c"W_OK", libc::W_OK),
    (c"X_OK", libc::X_OK),
    (c"O_RDONLY", libc::O_RDONLY),
    (c"O_WRONLY", libc::O_WRONLY),
    (c"O_RDWR", libc::O_RDWR),
    (c"O_APPEND", libc::O_APPEND),
    (c"O_CREAT", libc::O_CREAT),
    (c"O_EXCL", libc::O_EXCL),
    (c"O_TRUNC", libc::O_TRUNC),
    (c"O_NONBLOCK", libc::O_NONBLOCK),
    (c"O_NOCTTY", libc::O_NOCTTY),
    (c"O_SYNC", libc::O_SYNC),
    (c"O_CLOEXEC", libc::O_CLOEXEC),
    (c"O_DIRECTORY", libc::O_DIRECTORY),
    (c"O_NOFOLLOW", libc::O_NOFOLLOW),
    (c"WNOHANG", libc::WNOHANG),
    (c"WUNTRACED", libc::WUNTRACED),
    (c"WCONTINUED", libc::WCONTINUED),
    (c"EX_OK", 0),
    (c"EX_USAGE", 64),
    (c"EX_DATAERR", 65),
    (c"EX_NOINPUT", 66),
    (c"EX_NOUSER", 67),
    (c"EX_NOHOST", 68),
    (c"EX_UNAVAILABLE", 69),
    (c"EX_SOFTWARE", 70),
    (c"EX_OSERR", 71),
    (c"EX_OSFILE", 72),
    (c"EX_CANTCREAT", 73),
    (c"EX_IOERR", 74),
    (c"EX_TEMPFAIL", 75),
    (c"EX_PROTOCOL", 76),
    (c"EX_NOPERM", 77),
    (c"EX_CONFIG", 78),
];

fn initialize(_: Value) {
    // A failed import leaves its exception for the importing program.
    let _ = setup();
}

fn setup() -> PyResult<()> {
    let path = import(c"posixpath")?;
    let Some(os) = module(c"os") else {
        return Ok(());
    };
    for (name, value) in CONSTANTS.iter().chain(os_calls::CONSTANTS) {
        os.set_dict(name, &Py::Int(i64::from(*value)))?;
    }
    os.set_dict(c"path", &path.to_py())?;
    run_python_asset!(os, c"os.py", "python/os.py");
    Ok(())
}

fn initialize_core(_: Value) {
    let Some(core) = module(c"posix") else {
        return;
    };
    for (signature, function) in FUNCTIONS {
        bind(core, signature, *function);
    }
    for (name, value) in CONSTANTS.iter().chain(os_calls::CONSTANTS) {
        let _ = core.set_dict(name, &Py::Int(i64::from(*value)));
    }
    let _ = os_calls::register(core);
}

fn initialize_stat(_: Value) {
    if let Some(stat) = module(c"stat") {
        run_python_asset!(stat, c"stat.py", "python/stat.py");
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Any integer of the C library. Its types differ between platforms.
pub fn number<T: TryInto<i64>>(value: T) -> Py {
    Py::Int(value.try_into().unwrap_or(i64::MAX))
}

/// Repeat a system call that a signal interrupts.
fn retry(mut call: impl FnMut() -> c_int) -> PyResult<Result<c_int, c_int>> {
    loop {
        let result = call();
        if result >= 0 {
            return Ok(Ok(result));
        }
        match last_error() {
            libc::EINTR => signal::run_pending()?,
            errno => return Ok(Err(errno)),
        }
    }
}

/// A system call without a path in its error.
pub fn plain(call: impl FnMut() -> c_int) -> PyResult<Py> {
    match retry(call)? {
        Ok(_) => Ok(Py::None),
        Err(errno) => Err(raise_errno(errno, None, None)),
    }
}

fn on_path(path: &PathArgument, mut call: impl FnMut(&CStr) -> c_int) -> PyResult<Py> {
    let name = path.c_string()?;
    match retry(|| call(&name))? {
        Ok(_) => Ok(Py::None),
        Err(errno) => Err(path.error(errno)),
    }
}

fn directory(arguments: &Args, index: usize) -> PyResult<c_int> {
    arguments.some(index).map_or(Ok(libc::AT_FDCWD), c_integer)
}

const fn unless(condition: bool, flag: c_int) -> c_int {
    if condition { 0 } else { flag }
}

fn mode(arguments: &Args, index: usize) -> PyResult<libc::mode_t> {
    let value = c_integer(arguments.get(index)?)?;
    libc::mode_t::try_from(value.cast_unsigned() & 0o7777).map_err(|_| value_error("invalid mode"))
}

pub fn identifier(arguments: &Args, index: usize) -> PyResult<u32> {
    let value = arguments.get(index)?.index()?;
    if value == -1 {
        return Ok(u32::MAX);
    }
    u32::try_from(value).map_err(|_| raise(Error::Overflow, "uid or gid is out of range"))
}

/// Seconds since the epoch, rounded like `CPython`.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::suboptimal_flops,
    reason = "CPython computes file times with this rounding, and a fused operation would differ."
)]
pub fn seconds(whole: i64, nanoseconds: i64) -> f64 {
    whole as f64 + 1e-9 * nanoseconds as f64
}

/// Create an instance of a `StructSequence` class from `module`.
pub fn struct_sequence(
    home: &CStr,
    class: &CStr,
    values: Vec<Py>,
    fields: &[(&'static CStr, Py)],
) -> PyResult<Py> {
    let class = module(home)
        .and_then(|module| module.dict_attribute(class))
        .and_then(|class| class.as_type())
        .ok_or_else(|| raise(Error::Runtime, "a result class is missing"))?;
    let object = new_object(class, ());
    object.set_dict(c"_kipferl_native", &Py::Tuple(values))?;
    for (name, value) in fields {
        object.set_dict(name, value)?;
    }
    Ok(object.to_py())
}

// ---------------------------------------------------------------------------
// File status
// ---------------------------------------------------------------------------

fn status_result(status: &libc::stat) -> PyResult<Py> {
    let values = vec![
        number(status.st_mode),
        number(status.st_ino),
        number(status.st_dev),
        number(status.st_nlink),
        number(status.st_uid),
        number(status.st_gid),
        number(status.st_size),
        number(status.st_atime),
        number(status.st_mtime),
        number(status.st_ctime),
    ];
    let total = |whole: i64, nanoseconds: i64| {
        Py::Int(
            whole
                .saturating_mul(1_000_000_000)
                .saturating_add(nanoseconds),
        )
    };
    struct_sequence(
        c"os",
        c"stat_result",
        values,
        &[
            (c"st_mode", number(status.st_mode)),
            (c"st_ino", number(status.st_ino)),
            (c"st_dev", number(status.st_dev)),
            (c"st_nlink", number(status.st_nlink)),
            (c"st_uid", number(status.st_uid)),
            (c"st_gid", number(status.st_gid)),
            (c"st_size", number(status.st_size)),
            (
                c"st_atime",
                Py::Float(seconds(status.st_atime, status.st_atime_nsec)),
            ),
            (
                c"st_mtime",
                Py::Float(seconds(status.st_mtime, status.st_mtime_nsec)),
            ),
            (
                c"st_ctime",
                Py::Float(seconds(status.st_ctime, status.st_ctime_nsec)),
            ),
            (c"st_atime_ns", total(status.st_atime, status.st_atime_nsec)),
            (c"st_mtime_ns", total(status.st_mtime, status.st_mtime_nsec)),
            (c"st_ctime_ns", total(status.st_ctime, status.st_ctime_nsec)),
            (c"st_blksize", number(status.st_blksize)),
            (c"st_blocks", number(status.st_blocks)),
            (c"st_rdev", number(status.st_rdev)),
            #[cfg(target_os = "macos")]
            (
                c"st_birthtime",
                Py::Float(seconds(status.st_birthtime, status.st_birthtime_nsec)),
            ),
            #[cfg(target_os = "macos")]
            (c"st_flags", number(status.st_flags)),
        ],
    )
}

callback!(stat, |arguments| {
    let target = arguments.get(0)?;
    let follow = arguments.get(2)?.truthy()?;
    if arguments.some(1).is_none() {
        return status_result(&os_path::required(target, follow)?);
    }
    let path = path_argument(target)?;
    let found = status(&path.c_string()?, follow, directory(arguments, 1)?);
    status_result(&found.map_err(|errno| path.error(errno))?)
});

callback!(link_stat, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    let name = path.c_string()?;
    settle(&name);
    let found = status(&name, false, directory(arguments, 1)?);
    status_result(&found.map_err(|errno| path.error(errno))?)
});

callback!(descriptor_stat, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let found = file_status(descriptor).ok_or_else(|| raise_errno(last_error(), None, None))?;
    status_result(&found)
});

callback!(file_system, |arguments| {
    let target = arguments.get(0)?;
    let mut result = MaybeUninit::<libc::statvfs>::uninit();
    if target.value().integer().is_some() {
        let descriptor = c_integer(target)?;
        // SAFETY: `result` is writable for one structure.
        plain(|| unsafe { libc::fstatvfs(descriptor, result.as_mut_ptr()) })?;
    } else {
        // SAFETY: the path is NUL-terminated and `result` is writable.
        on_path(&path_argument(target)?, |path| unsafe {
            libc::statvfs(path.as_ptr(), result.as_mut_ptr())
        })?;
    }
    // SAFETY: the successful call above filled the structure.
    let result = unsafe { result.assume_init() };
    let fields = || {
        vec![
            (c"f_bsize", number(result.f_bsize)),
            (c"f_frsize", number(result.f_frsize)),
            (c"f_blocks", number(result.f_blocks)),
            (c"f_bfree", number(result.f_bfree)),
            (c"f_bavail", number(result.f_bavail)),
            (c"f_files", number(result.f_files)),
            (c"f_ffree", number(result.f_ffree)),
            (c"f_favail", number(result.f_favail)),
            (c"f_flag", number(result.f_flag)),
            (c"f_namemax", number(result.f_namemax)),
        ]
    };
    let values = fields().into_iter().map(|(_, value)| value).collect();
    let mut fields = fields();
    fields.push((c"f_fsid", number(result.f_fsid)));
    struct_sequence(c"os", c"statvfs_result", values, &fields)
});

// ---------------------------------------------------------------------------
// Directories
// ---------------------------------------------------------------------------

struct Directory(*mut libc::DIR);

impl Drop for Directory {
    fn drop(&mut self) {
        // SAFETY: the handle is open and this is its only owner.
        unsafe { libc::closedir(self.0) };
    }
}

struct Entry {
    name: Vec<u8>,
    kind: u8,
    inode: i64,
}

/// Read a whole directory. Entries keep the order of the file system.
fn read_directory(target: Option<Obj>) -> PyResult<(Vec<Entry>, bool)> {
    let path = target
        .filter(|target| target.value().integer().is_none())
        .map(path_argument)
        .transpose()?;
    let fail = |errno| {
        Err(path
            .as_ref()
            .map_or_else(|| raise_errno(errno, None, None), |path| path.error(errno)))
    };
    let handle = match (&path, target) {
        (Some(path), _) => {
            let name = path.c_string()?;
            // SAFETY: the path is NUL-terminated.
            unsafe { libc::opendir(name.as_ptr()) }
        }
        (None, Some(descriptor)) => {
            let descriptor = c_integer(descriptor)?;
            // SAFETY: a duplicate keeps the caller's descriptor open.
            unsafe {
                let copy = libc::fcntl(descriptor, libc::F_DUPFD_CLOEXEC, 0);
                libc::fdopendir(copy)
            }
        }
        // SAFETY: the path is NUL-terminated.
        (None, None) => unsafe { libc::opendir(c".".as_ptr()) },
    };
    if handle.is_null() {
        return fail(last_error());
    }
    let handle = Directory(handle);
    // SAFETY: the handle is open.
    unsafe { libc::rewinddir(handle.0) };
    let mut entries = Vec::new();
    loop {
        set_error(0);
        // SAFETY: the handle is open; the entry stays valid until the next
        // call, and its name is copied before that.
        let entry = unsafe { libc::readdir(handle.0).as_ref() };
        let Some(entry) = entry else {
            return match last_error() {
                0 => Ok((entries, path.is_some_and(|path| path.is_bytes()))),
                errno => fail(errno),
            };
        };
        // SAFETY: directory entries hold NUL-terminated names.
        let name = unsafe { CStr::from_ptr(entry.d_name.as_ptr()) }.to_bytes();
        if name != b"." && name != b".." {
            entries.push(Entry {
                name: name.to_vec(),
                kind: entry.d_type,
                inode: i64::try_from(entry.d_ino).unwrap_or(i64::MAX),
            });
        }
    }
}

callback!(list_directory, |arguments| {
    let (entries, as_bytes) = read_directory(arguments.some(0))?;
    Ok(Py::List(
        entries
            .iter()
            .map(|entry| name_result(&entry.name, as_bytes))
            .collect(),
    ))
});

callback!(scan_directory, |arguments| {
    let (entries, as_bytes) = read_directory(arguments.some(0))?;
    Ok(Py::List(
        entries
            .iter()
            .map(|entry| {
                Py::Tuple(vec![
                    name_result(&entry.name, as_bytes),
                    Py::Int(i64::from(entry.kind)),
                    Py::Int(entry.inode),
                ])
            })
            .collect(),
    ))
});

callback!(make_directory, |arguments| {
    let (mode, directory) = (mode(arguments, 1)?, directory(arguments, 2)?);
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(arguments.get(0)?)?, |path| unsafe {
        libc::mkdirat(directory, path.as_ptr(), mode)
    })
});

callback!(remove_directory, |arguments| {
    let directory = directory(arguments, 1)?;
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(arguments.get(0)?)?, |path| unsafe {
        libc::unlinkat(directory, path.as_ptr(), libc::AT_REMOVEDIR)
    })
});

callback!(unlink, |arguments| {
    let directory = directory(arguments, 1)?;
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(arguments.get(0)?)?, |path| unsafe {
        libc::unlinkat(directory, path.as_ptr(), 0)
    })
});

/// A call with two paths; errors name both.
fn on_paths(arguments: &Args, mut call: impl FnMut(&CStr, &CStr) -> c_int) -> PyResult<Py> {
    let source = path_argument(arguments.get(0)?)?;
    let target = path_argument(arguments.get(1)?)?;
    let (from, to) = (source.c_string()?, target.c_string()?);
    settle(&from);
    match retry(|| call(&from, &to))? {
        Ok(_) => Ok(Py::None),
        Err(errno) => Err(raise_errno(
            errno,
            Some(source.shown()),
            Some(target.shown()),
        )),
    }
}

callback!(rename, |arguments| {
    let (from, to) = (directory(arguments, 2)?, directory(arguments, 3)?);
    // SAFETY: both paths are NUL-terminated.
    on_paths(arguments, |source, target| unsafe {
        libc::renameat(from, source.as_ptr(), to, target.as_ptr())
    })
});

// Without a folder and with `follow_symlinks=True`, the default, `CPython` calls
// `link()`. Whether that follows a symbolic link is up to the system: Linux
// links the link itself, macOS the file behind it. `AT_SYMLINK_FOLLOW` would
// follow it everywhere, and `os.link()` could then reach a file that a program
// never named.
callback!(link, |arguments| {
    let (from, to) = (directory(arguments, 2)?, directory(arguments, 3)?);
    let follow = arguments.get(4)?.truthy()?;
    if follow && from == libc::AT_FDCWD && to == libc::AT_FDCWD {
        // SAFETY: both paths are NUL-terminated.
        return on_paths(arguments, |source, target| unsafe {
            libc::link(source.as_ptr(), target.as_ptr())
        });
    }
    let flags = if follow { libc::AT_SYMLINK_FOLLOW } else { 0 };
    // SAFETY: both paths are NUL-terminated.
    on_paths(arguments, |source, target| unsafe {
        libc::linkat(from, source.as_ptr(), to, target.as_ptr(), flags)
    })
});

callback!(symlink, |arguments| {
    let directory = directory(arguments, 3)?;
    // SAFETY: both paths are NUL-terminated.
    on_paths(arguments, |source, target| unsafe {
        libc::symlinkat(source.as_ptr(), directory, target.as_ptr())
    })
});

pub fn read_link(path: &CStr, directory: c_int) -> Result<Vec<u8>, c_int> {
    let mut buffer = vec![0_u8; 256];
    loop {
        // SAFETY: the path is NUL-terminated and the buffer writable.
        let length = unsafe {
            libc::readlinkat(
                directory,
                path.as_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
            )
        };
        let Ok(length) = usize::try_from(length) else {
            return Err(last_error());
        };
        if length < buffer.len() {
            buffer.truncate(length);
            return Ok(buffer);
        }
        buffer.resize(buffer.len().saturating_mul(2), 0);
    }
}

callback!(readlink, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    read_link(&path.c_string()?, directory(arguments, 1)?)
        .map(|target| path.result(&target))
        .map_err(|errno| path.error(errno))
});

// ---------------------------------------------------------------------------
// Attributes
// ---------------------------------------------------------------------------

callback!(change_mode, |arguments| {
    let mode = mode(arguments, 1)?;
    let target = arguments.get(0)?;
    if target.value().integer().is_some() {
        let descriptor = c_integer(target)?;
        // SAFETY: `fchmod` only takes integers.
        return plain(|| unsafe { libc::fchmod(descriptor, mode) });
    }
    let directory = directory(arguments, 2)?;
    let flags = unless(arguments.get(3)?.truthy()?, libc::AT_SYMLINK_NOFOLLOW);
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(target)?, |path| unsafe {
        libc::fchmodat(directory, path.as_ptr(), mode, flags)
    })
});

callback!(change_descriptor_mode, |arguments| {
    let (descriptor, mode) = (c_integer(arguments.get(0)?)?, mode(arguments, 1)?);
    // SAFETY: `fchmod` only takes integers.
    plain(|| unsafe { libc::fchmod(descriptor, mode) })
});

fn owner(arguments: &Args, directory: c_int, flags: c_int) -> PyResult<Py> {
    let (user, group) = (identifier(arguments, 1)?, identifier(arguments, 2)?);
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(arguments.get(0)?)?, |path| unsafe {
        libc::fchownat(directory, path.as_ptr(), user, group, flags)
    })
}

callback!(change_owner, |arguments| {
    let flags = unless(arguments.get(4)?.truthy()?, libc::AT_SYMLINK_NOFOLLOW);
    owner(arguments, directory(arguments, 3)?, flags)
});

callback!(change_link_owner, |arguments| owner(
    arguments,
    libc::AT_FDCWD,
    libc::AT_SYMLINK_NOFOLLOW
));

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "Finite times are floored; values beyond i64 saturate and the kernel rejects them."
)]
fn time_from_seconds(value: Obj) -> PyResult<libc::timespec> {
    if let Some(whole) = value.value().integer() {
        return Ok(libc::timespec {
            tv_sec: whole,
            tv_nsec: 0,
        });
    }
    let value = value.float()?;
    if !value.is_finite() {
        return Err(value_error("Invalid value NaN (not a number)"));
    }
    let whole = value.floor();
    Ok(libc::timespec {
        tv_sec: whole as i64,
        tv_nsec: (((value - whole) * 1e9).floor() as i64).clamp(0, 999_999_999),
    })
}

fn time_from_nanoseconds(value: Obj) -> PyResult<libc::timespec> {
    let value = value.index()?;
    Ok(libc::timespec {
        tv_sec: value.div_euclid(1_000_000_000),
        tv_nsec: value.rem_euclid(1_000_000_000),
    })
}

callback!(set_times, |arguments| {
    let pair = |value: Obj, name: &str| match value.sequence().as_deref() {
        Some([accessed, modified]) => Ok((*accessed, *modified)),
        _ => Err(type_error(&format!(
            "utime: '{name}' must be either a tuple of two ints or None"
        ))),
    };
    let times = match (arguments.some(1), arguments.some(2)) {
        (Some(_), Some(_)) => {
            return Err(value_error(
                "utime: you may specify either 'times' or 'ns' but not both",
            ));
        }
        (Some(times), None) => {
            let (accessed, modified) = pair(times, "times")?;
            Some([time_from_seconds(accessed)?, time_from_seconds(modified)?])
        }
        (None, Some(times)) => {
            let (accessed, modified) = pair(times, "ns")?;
            Some([
                time_from_nanoseconds(accessed)?,
                time_from_nanoseconds(modified)?,
            ])
        }
        (None, None) => None,
    };
    let times = times
        .as_ref()
        .map_or(std::ptr::null(), |times| times.as_ptr());
    let target = arguments.get(0)?;
    if target.value().integer().is_some() {
        let descriptor = c_integer(target)?;
        // SAFETY: `times` is null or points to two time values.
        return plain(|| unsafe { libc::futimens(descriptor, times) });
    }
    let directory = directory(arguments, 3)?;
    let flags = unless(arguments.get(4)?.truthy()?, libc::AT_SYMLINK_NOFOLLOW);
    let path = path_argument(target)?;
    settle(&path.c_string()?);
    // SAFETY: the path is NUL-terminated, and `times` is null or points to
    // two time values.
    on_path(&path, |path| unsafe {
        libc::utimensat(directory, path.as_ptr(), times, flags)
    })
});

callback!(access, |arguments| {
    let path = path_argument(arguments.get(0)?)?.c_string()?;
    let mode = c_integer(arguments.get(1)?)?;
    let directory = directory(arguments, 2)?;
    let flags = if arguments.get(3)?.truthy()? {
        libc::AT_EACCESS
    } else {
        0
    } | unless(arguments.get(4)?.truthy()?, libc::AT_SYMLINK_NOFOLLOW);
    // SAFETY: the path is NUL-terminated.
    let result = unsafe { libc::faccessat(directory, path.as_ptr(), mode, flags) };
    Ok(Py::Bool(result == 0))
});

callback!(truncate, |arguments| {
    let length = arguments.get(1)?.index()?;
    let target = arguments.get(0)?;
    if target.value().integer().is_some() {
        let descriptor = c_integer(target)?;
        // SAFETY: `ftruncate` only takes integers.
        return plain(|| unsafe { libc::ftruncate(descriptor, length) });
    }
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(target)?, |path| unsafe {
        libc::truncate(path.as_ptr(), length)
    })
});

callback!(truncate_descriptor, |arguments| {
    let (descriptor, length) = (c_integer(arguments.get(0)?)?, arguments.get(1)?.index()?);
    // SAFETY: `ftruncate` only takes integers.
    plain(|| unsafe { libc::ftruncate(descriptor, length) })
});

callback!(make_fifo, |arguments| {
    let mode = mode(arguments, 1)?;
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(arguments.get(0)?)?, |path| unsafe {
        libc::mkfifo(path.as_ptr(), mode)
    })
});

callback!(make_node, |arguments| {
    // The mode has the kind of the file too
    let mode = converted(arguments.get(1)?)?;
    let device = converted(arguments.get(2)?)?;
    let path = path_argument(arguments.get(0)?)?.c_string()?;
    // SAFETY: the path is NUL-terminated.
    match retry(|| unsafe { libc::mknod(path.as_ptr(), mode, device) })? {
        Ok(_) => Ok(Py::None),
        Err(errno) => Err(raise_errno(errno, None, None)),
    }
});

/// An integer argument in the C type that it is for.
fn converted<T: TryFrom<i64>>(value: Obj) -> PyResult<T> {
    T::try_from(value.index()?).map_err(|_| {
        raise(
            Error::Overflow,
            "Python int too large to convert to C unsigned int",
        )
    })
}

callback!(make_device, |arguments| {
    let major = converted(arguments.get(0)?)?;
    let minor = converted(arguments.get(1)?)?;
    Ok(number(libc::makedev(major, minor)))
});
callback!(device_major, |arguments| Ok(number(libc::major(
    converted(arguments.get(0)?)?
))));
callback!(device_minor, |arguments| Ok(number(libc::minor(
    converted(arguments.get(0)?)?
))));

// ---------------------------------------------------------------------------
// Descriptors
// ---------------------------------------------------------------------------

callback!(open, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    let name = path.c_string()?;
    let flags = c_integer(arguments.get(1)?)? | libc::O_CLOEXEC;
    let permissions = mode(arguments, 2)?;
    let directory = directory(arguments, 3)?;
    settle(&name);
    if directory == libc::AT_FDCWD {
        return match open_descriptor(&name, flags, c_uint::from(permissions)) {
            Ok(descriptor) => Ok(number(descriptor)),
            Err(Fail::Os(errno)) => Err(path.error(errno)),
            Err(_) => Err(Raised),
        };
    }
    // SAFETY: the path is NUL-terminated and the mode matches the variadic
    // argument of `openat`.
    let opened = retry(|| unsafe {
        libc::openat(directory, name.as_ptr(), flags, c_uint::from(permissions))
    })?;
    opened.map(number).map_err(|errno| path.error(errno))
});

callback!(close, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    // SAFETY: the program owns the descriptor it passes. EINTR must not repeat
    // the call, because the descriptor is gone by then.
    if unsafe { libc::close(descriptor) } != 0 && last_error() != libc::EINTR {
        return Err(raise_errno(last_error(), None, None));
    }
    Ok(Py::None)
});

callback!(close_range, |arguments| {
    for descriptor in c_integer(arguments.get(0)?)?.max(0)..c_integer(arguments.get(1)?)? {
        // SAFETY: the program asked to close every descriptor in this range.
        unsafe { libc::close(descriptor) };
    }
    Ok(Py::None)
});

fn transfer<T>(mut operation: impl FnMut() -> Result<T, Fail>) -> PyResult<T> {
    loop {
        match operation() {
            Err(Fail::Interrupted) => signal::run_pending()?,
            Err(Fail::Os(errno)) => return Err(raise_errno(errno, None, None)),
            Err(Fail::NeedMore) => return Err(raise(Error::Runtime, "unexpected stream state")),
            Ok(value) => return Ok(value),
        }
    }
}

callback!(read, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let length = usize::try_from(arguments.get(1)?.index()?)
        .map_err(|_| raise_errno(libc::EINVAL, None, None))?;
    transfer(|| read_descriptor(descriptor, length)).map(Py::Bytes)
});

callback!(write, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let data = arguments.get(1)?.bytes_like()?;
    transfer(|| write_descriptor(descriptor, &data)).map(number)
});

callback!(seek, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let position = arguments.get(1)?.index()?;
    let whence = c_integer(arguments.get(2)?)?;
    // SAFETY: `lseek` only takes integers.
    let position = unsafe { libc::lseek(descriptor, position, whence) };
    if position < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    Ok(Py::Int(position))
});

callback!(duplicate, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    // SAFETY: `fcntl` with F_DUPFD_CLOEXEC only takes integers.
    let copy = unsafe { libc::fcntl(descriptor, libc::F_DUPFD_CLOEXEC, 0) };
    if copy < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    Ok(number(copy))
});

callback!(duplicate_to, |arguments| {
    let (from, to) = (c_integer(arguments.get(0)?)?, c_integer(arguments.get(1)?)?);
    // SAFETY: `dup2` only takes integers.
    plain(|| unsafe { libc::dup2(from, to) })?;
    if !arguments.get(2)?.truthy()? {
        // SAFETY: `fcntl` with F_SETFD only takes integers.
        plain(|| unsafe { libc::fcntl(to, libc::F_SETFD, libc::FD_CLOEXEC) })?;
    }
    Ok(number(to))
});

/// A pipe whose ends no child inherits by accident.
pub fn new_pipe() -> Result<[c_int; 2], c_int> {
    let mut ends = [0; 2];
    #[cfg(target_os = "linux")]
    // SAFETY: `ends` has room for both descriptors.
    let result = unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) };
    #[cfg(not(target_os = "linux"))]
    // SAFETY: `ends` has room for both descriptors, which are valid afterwards.
    let result = unsafe {
        let result = libc::pipe(ends.as_mut_ptr());
        if result == 0 {
            for end in ends {
                libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC);
            }
        }
        result
    };
    if result == 0 {
        Ok(ends)
    } else {
        Err(last_error())
    }
}

callback!(pipe, |_| new_pipe()
    .map(|ends| Py::Tuple(ends.into_iter().map(number).collect()))
    .map_err(|errno| raise_errno(errno, None, None)));

callback!(is_terminal, |arguments| Ok(Py::Bool(
    super::file_types::is_terminal(c_integer(arguments.get(0)?)?)
)));

callback!(terminal_name, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    // SAFETY: the result is null or a string in static storage, which is
    // copied before the next call.
    unsafe {
        let name = libc::ttyname(descriptor);
        if name.is_null() {
            return Err(raise_errno(last_error(), None, None));
        }
        Ok(name_result(CStr::from_ptr(name).to_bytes(), false))
    }
});

fn descriptor_of(value: Obj) -> PyResult<c_int> {
    if value.value().integer().is_none()
        && let Some(method) = value.lookup(c"fileno")?
    {
        return c_integer(method.call(&[])?);
    }
    c_integer(value)
}

callback!(synchronize, |arguments| {
    let descriptor = descriptor_of(arguments.get(0)?)?;
    // SAFETY: `fsync` only takes an integer.
    plain(|| unsafe { libc::fsync(descriptor) })
});

callback!(synchronize_all, |_| {
    // SAFETY: `sync` takes no arguments.
    unsafe { libc::sync() };
    Ok(Py::None)
});

fn flags(descriptor: c_int, command: c_int) -> PyResult<c_int> {
    // SAFETY: the commands F_GETFD and F_GETFL only take integers.
    let flags = unsafe { libc::fcntl(descriptor, command) };
    if flags < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    Ok(flags)
}

callback!(is_inheritable, |arguments| {
    let flags = flags(c_integer(arguments.get(0)?)?, libc::F_GETFD)?;
    Ok(Py::Bool(flags & libc::FD_CLOEXEC == 0))
});

callback!(set_inheritable, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let flags = unless(arguments.get(1)?.truthy()?, libc::FD_CLOEXEC);
    // SAFETY: `fcntl` with F_SETFD only takes integers.
    plain(|| unsafe { libc::fcntl(descriptor, libc::F_SETFD, flags) })
});

callback!(is_blocking, |arguments| {
    let flags = flags(c_integer(arguments.get(0)?)?, libc::F_GETFL)?;
    Ok(Py::Bool(flags & libc::O_NONBLOCK == 0))
});

callback!(set_blocking, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let old = flags(descriptor, libc::F_GETFL)?;
    let new = (old & !libc::O_NONBLOCK) | unless(arguments.get(1)?.truthy()?, libc::O_NONBLOCK);
    // SAFETY: `fcntl` with F_SETFL only takes integers.
    plain(|| unsafe { libc::fcntl(descriptor, libc::F_SETFL, new) })
});

// ---------------------------------------------------------------------------
// The process
// ---------------------------------------------------------------------------

pub fn working_directory() -> Result<Vec<u8>, c_int> {
    use std::os::unix::ffi::OsStringExt;
    std::env::current_dir()
        .map(|path| path.into_os_string().into_vec())
        .map_err(|error| error.raw_os_error().unwrap_or(libc::ENOENT))
}

callback!(current_directory, |_| working_directory()
    .map(|path| name_result(&path, false))
    .map_err(|errno| raise_errno(errno, None, None)));

callback!(current_directory_bytes, |_| working_directory()
    .map(Py::Bytes)
    .map_err(|errno| raise_errno(errno, None, None)));

callback!(change_directory, |arguments| {
    let target = arguments.get(0)?;
    if target.value().integer().is_some() {
        let descriptor = c_integer(target)?;
        // SAFETY: `fchdir` only takes an integer.
        return plain(|| unsafe { libc::fchdir(descriptor) });
    }
    // SAFETY: the path is NUL-terminated.
    on_path(&path_argument(target)?, |path| unsafe {
        libc::chdir(path.as_ptr())
    })
});

callback!(process, |_| Ok(number(std::process::id())));
callback!(parent_process, |_| Ok(number(
    std::os::unix::process::parent_id()
)));
callback!(user, |_| {
    // SAFETY: the call takes no arguments and cannot fail.
    Ok(number(unsafe { libc::getuid() }))
});
callback!(effective_user, |_| {
    // SAFETY: the call takes no arguments and cannot fail.
    Ok(number(unsafe { libc::geteuid() }))
});
callback!(group, |_| {
    // SAFETY: the call takes no arguments and cannot fail.
    Ok(number(unsafe { libc::getgid() }))
});
callback!(effective_group, |_| {
    // SAFETY: the call takes no arguments and cannot fail.
    Ok(number(unsafe { libc::getegid() }))
});
callback!(process_group, |_| {
    // SAFETY: the call takes no arguments and cannot fail.
    Ok(number(unsafe { libc::getpgrp() }))
});

callback!(groups, |_| {
    // SAFETY: a size of zero only asks for the number of groups.
    let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
    let mut groups: Vec<libc::gid_t> = vec![0; usize::try_from(count).unwrap_or(0)];
    // SAFETY: the vector has room for `count` groups.
    let count = unsafe { libc::getgroups(count.max(0), groups.as_mut_ptr()) };
    if count < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    groups.truncate(usize::try_from(count).unwrap_or(0));
    Ok(Py::List(groups.into_iter().map(number).collect()))
});

callback!(login, |_| {
    // SAFETY: the result is null or a static string, copied at once.
    unsafe {
        let name = libc::getlogin();
        if name.is_null() {
            return Err(raise_errno(last_error(), None, None));
        }
        Ok(name_result(CStr::from_ptr(name).to_bytes(), false))
    }
});

fn process_argument(arguments: &Args, index: usize) -> PyResult<libc::pid_t> {
    c_integer(arguments.get(index)?)
}

/// A call that returns an identifier or -1.
fn identifier_result(result: libc::pid_t) -> PyResult<Py> {
    if result < 0 {
        Err(raise_errno(last_error(), None, None))
    } else {
        Ok(number(result))
    }
}

callback!(process_group_of, |arguments| {
    let process = process_argument(arguments, 0)?;
    // SAFETY: `getpgid` only takes an integer.
    identifier_result(unsafe { libc::getpgid(process) })
});

callback!(session, |arguments| {
    let process = process_argument(arguments, 0)?;
    // SAFETY: `getsid` only takes an integer.
    identifier_result(unsafe { libc::getsid(process) })
});

callback!(start_session, |_| {
    // SAFETY: `setsid` takes no arguments.
    identifier_result(unsafe { libc::setsid() })?;
    Ok(Py::None)
});

callback!(set_process_group, |arguments| {
    let (process, group) = (
        process_argument(arguments, 0)?,
        process_argument(arguments, 1)?,
    );
    // SAFETY: `setpgid` only takes integers.
    plain(|| unsafe { libc::setpgid(process, group) })
});

callback!(kill, |arguments| {
    let (process, number) = (
        process_argument(arguments, 0)?,
        c_integer(arguments.get(1)?)?,
    );
    // SAFETY: `kill` only takes integers.
    plain(|| unsafe { libc::kill(process, number) })?;
    signal::run_pending()?;
    Ok(Py::None)
});

callback!(kill_group, |arguments| {
    let (group, number) = (
        process_argument(arguments, 0)?,
        c_integer(arguments.get(1)?)?,
    );
    // SAFETY: `killpg` only takes integers.
    plain(|| unsafe { libc::killpg(group, number) })?;
    signal::run_pending()?;
    Ok(Py::None)
});

callback!(nice, |arguments| {
    let increment = c_integer(arguments.get(0)?)?;
    set_error(0);
    // SAFETY: `nice` only takes an integer.
    let value = unsafe { libc::nice(increment) };
    if value == -1 && last_error() != 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    Ok(number(value))
});

callback!(mask, |arguments| {
    let mask = mode(arguments, 0)?;
    // SAFETY: `umask` only takes an integer and cannot fail.
    Ok(number(unsafe { libc::umask(mask) }))
});

callback!(system_name, |_| {
    let mut name = MaybeUninit::<libc::utsname>::uninit();
    // SAFETY: `name` is writable; success fills it with C strings.
    let name = unsafe {
        if libc::uname(name.as_mut_ptr()) < 0 {
            return Err(raise_errno(last_error(), None, None));
        }
        name.assume_init()
    };
    let text = |field: &[std::ffi::c_char]| {
        // SAFETY: each field is NUL-terminated.
        name_result(unsafe { CStr::from_ptr(field.as_ptr()) }.to_bytes(), false)
    };
    let fields = || {
        vec![
            (c"sysname", text(&name.sysname)),
            (c"nodename", text(&name.nodename)),
            (c"release", text(&name.release)),
            (c"version", text(&name.version)),
            (c"machine", text(&name.machine)),
        ]
    };
    let values = fields().into_iter().map(|(_, value)| value).collect();
    struct_sequence(c"os", c"uname_result", values, &fields())
});

callback!(processors, |_| {
    // SAFETY: `sysconf` only takes an integer.
    let count = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    Ok(if count > 0 { number(count) } else { Py::None })
});

callback!(usable_processors, |_| Ok(
    std::thread::available_parallelism().map_or(Py::None, |count| number(count.get()))
));

callback!(load, |_| {
    let mut values = [0.0_f64; 3];
    // SAFETY: the array has room for three values.
    if unsafe { libc::getloadavg(values.as_mut_ptr(), 3) } != 3 {
        return Err(raise(Error::Runtime, "Load averages are unobtainable"));
    }
    Ok(Py::Tuple(values.into_iter().map(Py::Float).collect()))
});

callback!(random, |arguments| {
    let size = usize::try_from(arguments.get(0)?.index()?)
        .map_err(|_| value_error("negative argument not allowed"))?;
    random_bytes(size).map(Py::Bytes)
});

/// Bytes from the system's secure random source.
pub fn random_bytes(size: usize) -> PyResult<Vec<u8>> {
    let mut data = vec![0_u8; size];
    // The system limits one request to 256 bytes on every platform.
    for chunk in data.chunks_mut(256) {
        // SAFETY: the chunk is writable for its length. The libc crate has no
        // getentropy for musl, so this uses the declaration in random.
        plain(|| unsafe { super::random::getentropy(chunk.as_mut_ptr().cast(), chunk.len()) })?;
    }
    Ok(data)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "Clock ticks stay far below 2^53."
)]
fn ticks(value: libc::clock_t) -> Py {
    // SAFETY: `sysconf` only takes an integer.
    let rate = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    Py::Float(value as f64 / rate.max(1) as f64)
}

callback!(times, |_| {
    let mut usage = MaybeUninit::<libc::tms>::uninit();
    // SAFETY: `usage` is writable; the call always fills it.
    let (elapsed, usage) = unsafe {
        let elapsed = libc::times(usage.as_mut_ptr());
        (elapsed, usage.assume_init())
    };
    let fields = || {
        vec![
            (c"user", ticks(usage.tms_utime)),
            (c"system", ticks(usage.tms_stime)),
            (c"children_user", ticks(usage.tms_cutime)),
            (c"children_system", ticks(usage.tms_cstime)),
            (c"elapsed", ticks(elapsed)),
        ]
    };
    let values = fields().into_iter().map(|(_, value)| value).collect();
    struct_sequence(c"os", c"times_result", values, &fields())
});

callback!(terminal_size, |arguments| {
    let descriptor = c_integer(arguments.get(0)?)?;
    let mut size = MaybeUninit::<libc::winsize>::zeroed();
    // SAFETY: TIOCGWINSZ fills the structure it is given, and an all-zero
    // structure is valid.
    let size = unsafe {
        if libc::ioctl(descriptor, libc::TIOCGWINSZ, size.as_mut_ptr()) < 0 {
            return Err(raise_errno(last_error(), None, None));
        }
        size.assume_init()
    };
    let fields = || {
        vec![
            (c"columns", number(size.ws_col)),
            (c"lines", number(size.ws_row)),
        ]
    };
    let values = fields().into_iter().map(|(_, value)| value).collect();
    struct_sequence(c"os", c"terminal_size", values, &fields())
});

/// Before another process reads files, write out what abandoned file objects
/// still hold. `CPython` did that when it freed them.
pub fn settle_all() {
    if has_unwritten() {
        collect();
    }
}

callback!(system, |arguments| {
    let command = path_argument(arguments.get(0)?)?.c_string()?;
    settle_all();
    // SAFETY: the command is NUL-terminated.
    Ok(number(unsafe { libc::system(command.as_ptr()) }))
});

callback!(leave, |arguments| {
    let status = c_integer(arguments.get(0)?)?;
    // SAFETY: the program asks to end without cleanup.
    unsafe { libc::_exit(status) }
});

callback!(abort, |_| std::process::abort());

callback!(wait_process, |arguments| {
    let process = process_argument(arguments, 0)?;
    let options = c_integer(arguments.get(1)?)?;
    let mut status = 0;
    // SAFETY: `status` is writable.
    match retry(|| unsafe { libc::waitpid(process, &raw mut status, options) })? {
        Ok(process) => Ok(Py::Tuple(vec![number(process), number(status)])),
        Err(errno) => Err(raise_errno(errno, None, None)),
    }
});

callback!(fork, |_| {
    // Buffered output must not appear twice.
    flush_all();
    // SAFETY: the interpreter runs on one thread, so the child is complete.
    identifier_result(unsafe { libc::fork() })
});

callback!(execute, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    let name = path.c_string()?;
    let words: Vec<CString> = arguments
        .get(1)?
        .map_items(|word| path_argument(word)?.c_string())
        .ok_or_else(|| type_error("execv() arg 2 must be a tuple or list"))??;
    if words.is_empty() {
        return Err(value_error("execv() arg 2 must not be empty"));
    }
    let variables = arguments.optional(2).map(environment_block).transpose()?;
    let pointers = |strings: &[CString]| {
        let mut pointers: Vec<_> = strings.iter().map(|text| text.as_ptr()).collect();
        pointers.push(std::ptr::null());
        pointers
    };
    settle_all();
    flush_all();
    let words_table = pointers(&words);
    // SAFETY: every table ends with a null pointer, and its strings outlive
    // the call.
    unsafe {
        if let Some(variables) = &variables {
            let variables_table = pointers(variables);
            libc::execve(
                name.as_ptr(),
                words_table.as_ptr(),
                variables_table.as_ptr(),
            );
        } else {
            libc::execv(name.as_ptr(), words_table.as_ptr());
        }
    }
    Err(path.error(last_error()))
});

/// `NAME=value` strings from any mapping.
pub fn environment_block(mapping: Obj) -> PyResult<Vec<CString>> {
    let items = mapping.call_method(c"items", &[])?;
    let mut block = Vec::new();
    items.for_each(|item| {
        let Some([name, value]) = item
            .sequence()
            .and_then(|pair| <[Obj; 2]>::try_from(pair).ok())
        else {
            return Err(type_error("env.items() must yield pairs"));
        };
        let name = path_argument(name)?.bytes;
        if name.is_empty() || name.contains(&b'=') {
            return Err(value_error("illegal environment variable name"));
        }
        let mut entry = name;
        entry.push(b'=');
        entry.extend(path_argument(value)?.bytes);
        block.push(CString::new(entry).map_err(|_| value_error("embedded null byte"))?);
        Ok(())
    })?;
    Ok(block)
}

callback!(describe, |arguments| Ok(Py::from(strerror(c_integer(
    arguments.get(0)?
)?))));

callback!(set_variable, |arguments| {
    let name = path_argument(arguments.get(0)?)?;
    let value = path_argument(arguments.get(1)?)?;
    if name.bytes.is_empty() || name.bytes.contains(&b'=') {
        return Err(value_error("illegal environment variable name"));
    }
    let (name, value) = (name.c_string()?, value.c_string()?);
    // SAFETY: both strings are NUL-terminated, and the interpreter is the only
    // thread that reads or changes the environment.
    plain(|| unsafe { libc::setenv(name.as_ptr(), value.as_ptr(), 1) })
});

callback!(unset_variable, |arguments| {
    let name = path_argument(arguments.get(0)?)?.c_string()?;
    // SAFETY: as in `set_variable`.
    plain(|| unsafe { libc::unsetenv(name.as_ptr()) })
});

callback!(environment, |_| {
    use std::os::unix::ffi::OsStringExt;
    Ok(Py::List(
        std::env::vars_os()
            .map(|(name, value)| {
                Py::Tuple(vec![
                    name_result(&name.into_vec(), false),
                    name_result(&value.into_vec(), false),
                ])
            })
            .collect(),
    ))
});

callback!(home, |arguments| {
    let user = arguments.some(0).map(path_argument).transpose()?;
    Ok(
        os_path::home_directory(user.as_ref().map(|user| user.bytes.as_slice()))
            .map_or(Py::None, |home| name_result(&home, false)),
    )
});

callback!(encode, |arguments| {
    let path = super::filesystem_core::fspath(arguments.get(0)?)?;
    path.str_bytes().map_or_else(
        || Ok(path.to_py()),
        |text| encode_name(&text).map(Py::Bytes),
    )
});

callback!(decode, |arguments| {
    let path = super::filesystem_core::fspath(arguments.get(0)?)?;
    Ok(path
        .bytes()
        .map_or_else(|| path.to_py(), |bytes| Py::Str(decode_name(&bytes))))
});
