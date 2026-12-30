# The os module on top of the native posix module.
#
# walk(), makedirs(), renames(), removedirs() and popen() are adapted from
# CPython 3.12. See LICENSE-PSF.txt for the licence.

import posix as _posix
import sys as _sys
from abc import ABC as _ABC, abstractmethod as _abstractmethod
from _structseq import StructSequence as _StructSequence
from posix import (
    abort, access, chdir, chmod, chown, close, closerange, cpu_count, dup,
    dup2, execv, fchdir, fchmod, fdatasync, fork, fsdecode, fsencode, fstat,
    fsync, ftruncate, get_blocking, get_inheritable, get_terminal_size,
    getcwd, getcwdb, getegid, geteuid, getgid, getgroups, getloadavg,
    getlogin, getpgid, getpgrp, getpid, getppid, getsid, getuid, isatty,
    kill, killpg, lchown, link, listdir, lseek, lstat, major,
    makedev, minor, mkdir, mkfifo, mknod, nice,
    open, pipe, putenv, read, readlink, remove, rename, replace, rmdir,
    set_blocking, set_inheritable, setpgid, setsid, stat, statvfs, strerror,
    symlink, sync, system, times, truncate, ttyname, umask, uname, unlink,
    unsetenv, urandom, utime, waitpid, write, _exit)

for _name in ("pread", "pwrite", "lockf", "fchown", "chroot", "setuid", "seteuid",
              "setreuid", "setgid", "setegid", "setregid", "getpriority",
              "setpriority", "sched_yield", "tcgetpgrp", "tcsetpgrp",
              "openpty", "sysconf", "listxattr",
              "getxattr", "setxattr", "removexattr"):
    if hasattr(_posix, _name):
        globals()[_name] = getattr(_posix, _name)
sysconf_names = dict(_posix.sysconf_table)

error = OSError
name = "posix"
linesep = "\n"
curdir = path.curdir
pardir = path.pardir
sep = path.sep
extsep = path.extsep
altsep = path.altsep
pathsep = path.pathsep
defpath = path.defpath
devnull = path.devnull
fspath = path._kipferl_fspath
SEEK_SET = 0
SEEK_CUR = 1
SEEK_END = 2
P_WAIT = 0
P_NOWAIT = P_NOWAITO = 1
supports_bytes_environ = True
supports_follow_symlinks = {stat, chown, link, access, utime}
supports_dir_fd = {stat, open, mkdir, unlink, rmdir, rename, symlink, readlink,
                   access, chmod, chown, link, utime}
supports_effective_ids = {access}
supports_fd = {stat, chdir, chmod, listdir, truncate, statvfs, utime}


class stat_result(_StructSequence):
    _title = "os.stat_result"
    _fields = ("st_mode", "st_ino", "st_dev", "st_nlink", "st_uid", "st_gid",
               "st_size", "st_atime", "st_mtime", "st_ctime")
    _extra = ("st_atime", "st_mtime", "st_ctime", "st_atime_ns", "st_mtime_ns",
              "st_ctime_ns", "st_blksize", "st_blocks", "st_rdev")


class statvfs_result(_StructSequence):
    _title = "os.statvfs_result"
    _fields = ("f_bsize", "f_frsize", "f_blocks", "f_bfree", "f_bavail",
               "f_files", "f_ffree", "f_favail", "f_flag", "f_namemax")
    _extra = ("f_fsid",)


class uname_result(_StructSequence):
    _title = "posix.uname_result"
    _fields = ("sysname", "nodename", "release", "version", "machine")


class times_result(_StructSequence):
    _title = "posix.times_result"
    _fields = ("user", "system", "children_user", "children_system", "elapsed")


class terminal_size(_StructSequence):
    _title = "os.terminal_size"
    _fields = ("columns", "lines")


class PathLike(_ABC):
    """Base class for objects that represent a file system path."""

    @_abstractmethod
    def __fspath__(self):
        raise NotImplementedError

    @classmethod
    def __subclasshook__(cls, subclass):
        if cls is not PathLike:
            return NotImplemented
        while subclass is not None:
            method = subclass.__dict__.get("__fspath__", cls)
            if method is not cls:
                return NotImplemented if method is None else True
            subclass = subclass.__base__
        return NotImplemented


# ---------------------------------------------------------------------------
# Environment
# ---------------------------------------------------------------------------

def _check_text(value):
    if not isinstance(value, str):
        raise TypeError("str expected, not %s" % type(value).__name__)
    return value


def _check_bytes(value):
    if not isinstance(value, bytes):
        raise TypeError("bytes expected, not %s" % type(value).__name__)
    return value


class _Environ:
    """The process environment. Changes reach child processes."""

    def __init__(self, data):
        self._data = data

    def __getitem__(self, key):
        _check_text(key)
        if key not in self._data:
            raise KeyError(key)
        return self._data[key]

    def __setitem__(self, key, value):
        _check_text(key)
        _check_text(value)
        putenv(key, value)
        self._data[key] = value

    def __delitem__(self, key):
        _check_text(key)
        if key not in self._data:
            raise KeyError(key)
        unsetenv(key)
        del self._data[key]

    def __contains__(self, key):
        return key in self._data

    def __iter__(self):
        return iter(list(self._data))

    def __len__(self):
        return len(self._data)

    def __eq__(self, other):
        if isinstance(other, _Environ):
            return self._data == other._data
        if isinstance(other, dict):
            return self._data == other
        return NotImplemented

    def __ne__(self, other):
        return not self == other

    def __repr__(self):
        return "environ({%s})" % ", ".join(
            ["%r: %r" % (key, value) for key, value in self._data.items()])

    def __or__(self, other):
        merged = dict(self._data)
        merged.update(other)
        return merged

    def __ror__(self, other):
        merged = dict(other)
        merged.update(self._data)
        return merged

    def __ior__(self, other):
        self.update(other)
        return self

    def keys(self):
        return self._data.keys()

    def values(self):
        return self._data.values()

    def items(self):
        return self._data.items()

    def get(self, key, default=None):
        return self._data.get(key, default)

    def copy(self):
        return dict(self._data)

    def setdefault(self, key, value):
        if key not in self._data:
            self[key] = value
        return self[key]

    def pop(self, key, default="\0missing"):
        if key not in self._data:
            if default == "\0missing":
                raise KeyError(key)
            return default
        value = self._data[key]
        del self[key]
        return value

    def popitem(self):
        for key in list(self._data):
            return key, self.pop(key)
        raise KeyError("popitem(): environment is empty")

    def clear(self):
        for key in list(self._data):
            del self[key]

    def update(self, *args, **kwargs):
        changes = dict(*args)
        changes.update(kwargs)
        for key, value in changes.items():
            self[key] = value


class _EnvironBytes:
    """The same environment with names and values as bytes."""

    def __getitem__(self, key):
        _bytes(key)
        try:
            return fsencode(environ[fsdecode(key)])
        except KeyError:
            raise KeyError(key) from None

    def __setitem__(self, key, value):
        environ[fsdecode(_bytes(key))] = fsdecode(_bytes(value))

    def __delitem__(self, key):
        del environ[fsdecode(_bytes(key))]

    def __contains__(self, key):
        return fsdecode(key) in environ

    def __iter__(self):
        return iter([fsencode(key) for key in environ])

    def __len__(self):
        return len(environ)

    def get(self, key, default=None):
        return self[key] if key in self else default

    def keys(self):
        return list(self)

    def items(self):
        return [(key, self[key]) for key in self]

    def values(self):
        return [self[key] for key in self]


def _createenviron():
    def encode(value):
        return fsencode(_check_text(value))

    # Pickle refuses a local function. It refuses both objects for that reason, as in CPython:
    # a copy would change the environment of another process.
    result = _Environ(dict(_posix.environment()))
    result.encodekey = result.encodevalue = encode
    return result


environ = _createenviron()
environb = _EnvironBytes()
environb.encodekey = _check_bytes
_bytes = _check_bytes
del _check_bytes


def getenv(key, default=None):
    return environ.get(key, default)


def getenvb(key, default=None):
    return environb.get(key, default)


def get_exec_path(env=None):
    if env is None:
        env = environ
    search = env.get("PATH")
    return (defpath if search is None else search).split(pathsep)


# ---------------------------------------------------------------------------
# Directories
# ---------------------------------------------------------------------------

class DirEntry:
    def __init__(self, directory, name, kind, inode):
        self.name = name
        # the names in an open folder count from that folder
        self._folder = directory if isinstance(directory, int) else None
        if self._folder is None:
            self.path = path.join(directory, name)
        else:
            self.path = name
        self._kind = kind
        self._inode = inode
        self._status = None
        self._link_status = None

    def __fspath__(self):
        return self.path

    def __repr__(self):
        return "<DirEntry %r>" % (self.name,)

    def inode(self):
        return self._inode

    def stat(self, follow_symlinks=True):
        if follow_symlinks and self.is_symlink():
            if self._status is None:
                self._status = _posix.stat(self.path, dir_fd=self._folder)
            return self._status
        if self._link_status is None:
            self._link_status = lstat(self.path, dir_fd=self._folder)
        return self._link_status

    def is_symlink(self):
        if self._kind:
            return self._kind == 10
        try:
            if self._link_status is None:
                self._link_status = lstat(self.path, dir_fd=self._folder)
        except FileNotFoundError:
            return False
        import stat as _stat
        return _stat.S_ISLNK(self._link_status.st_mode)

    def is_junction(self):
        return False

    def _is(self, kind, mode, follow_symlinks):
        if self._kind and not (follow_symlinks and self._kind == 10):
            return self._kind == kind
        try:
            status = self.stat(follow_symlinks=follow_symlinks)
        except FileNotFoundError:
            return False
        import stat as _stat
        return _stat.S_IFMT(status.st_mode) == mode

    def is_dir(self, follow_symlinks=True):
        import stat as _stat
        return self._is(4, _stat.S_IFDIR, follow_symlinks)

    def is_file(self, follow_symlinks=True):
        import stat as _stat
        return self._is(8, _stat.S_IFREG, follow_symlinks)


class _ScandirIterator:
    def __init__(self, directory):
        if directory is None:
            directory = "."
        self._entries = _posix.scan(directory)
        self._directory = directory if isinstance(directory, int) else fspath(directory)
        self._index = 0

    def __iter__(self):
        return self

    def __next__(self):
        if self._index >= len(self._entries):
            raise StopIteration
        name, kind, inode = self._entries[self._index]
        self._index += 1
        return DirEntry(self._directory, name, kind, inode)

    def __enter__(self):
        return self

    def __exit__(self, *exception):
        self.close()

    def close(self):
        self._entries = []


def scandir(path=None):
    return _ScandirIterator(path)


def makedirs(name, mode=0o777, exist_ok=False):
    """Create a leaf directory and all intermediate ones."""
    head, tail = path.split(name)
    if not tail:
        head, tail = path.split(head)
    if head and tail and not path.exists(head):
        try:
            makedirs(head, exist_ok=exist_ok)
        except FileExistsError:
            # Defeats race condition when another thread created the path
            pass
        dot = curdir
        if isinstance(tail, bytes):
            dot = b"."
        if tail == dot:           # xxx/newdir/. exists if xxx/newdir exists
            return
    try:
        mkdir(name, mode)
    except OSError:
        # Cannot rely on checking for EEXIST, since the operating system
        # could give priority to other errors like EACCES or EROFS
        if not exist_ok or not path.isdir(name):
            raise


def removedirs(name):
    """Remove a leaf directory and all empty intermediate ones."""
    rmdir(name)
    head, tail = path.split(name)
    if not tail:
        head, tail = path.split(head)
    while head and tail:
        try:
            rmdir(head)
        except OSError:
            break
        head, tail = path.split(head)


def renames(old, new):
    """Rename, creating missing directories and pruning empty ones."""
    head, tail = path.split(new)
    if head and tail and not path.exists(head):
        makedirs(head)
    rename(old, new)
    head, tail = path.split(old)
    if head and tail:
        try:
            removedirs(head)
        except OSError:
            pass


def walk(top, topdown=True, onerror=None, followlinks=False):
    """Yield (dirpath, dirnames, filenames) for a directory tree."""
    stack = [fspath(top)]
    while stack:
        top = stack.pop()
        if isinstance(top, tuple):
            yield top
            continue
        dirs = []
        nondirs = []
        walk_dirs = []
        try:
            entries = _posix.scan(top)
        except OSError as error:
            if onerror is not None:
                onerror(error)
            continue
        for name, kind, inode in entries:
            if kind == 4:
                is_dir = True
            elif kind in (0, 10):
                is_dir = path.isdir(path.join(top, name))
            else:
                is_dir = False
            if is_dir:
                dirs.append(name)
            else:
                nondirs.append(name)
            if not topdown and is_dir:
                # Bottom-up: traverse into sub-directory, but exclude
                # symlinks to directories if followlinks is False
                full = path.join(top, name)
                if followlinks or not (kind == 10 or kind == 0
                                       and path.islink(full)):
                    walk_dirs.append(full)
        if topdown:
            yield top, dirs, nondirs
            # The caller may have changed dirs, so look at each name again.
            for name in reversed(dirs):
                full = path.join(top, name)
                if followlinks or not path.islink(full):
                    stack.append(full)
        else:
            stack.append((top, dirs, nondirs))
            for full in reversed(walk_dirs):
                stack.append(full)


# ---------------------------------------------------------------------------
# Files and processes
# ---------------------------------------------------------------------------

def fdopen(fd, mode="r", buffering=-1, encoding=None, *args, **kwargs):
    if not isinstance(fd, int):
        raise TypeError("invalid fd type (%s, expected integer)" % type(fd))
    if "b" not in mode and encoding is None:
        encoding = "locale"
    from io import open as open_file
    return open_file(fd, mode, buffering, encoding, *args, **kwargs)


def execve(path, argv, env):
    _posix.execve(path, argv, env)


def execl(file, *args):
    execv(file, args)


def execle(file, *args):
    execve(file, args[:-1], args[-1])


def execlp(file, *args):
    execvp(file, args)


def execvp(file, args):
    execvpe(file, args, environ)


def execvpe(file, args, env):
    if path.dirname(file):
        execve(file, args, env)
        return
    saved = None
    failure = None
    for directory in get_exec_path(env):
        try:
            execve(path.join(directory, fsdecode(file)), args, env)
        except (FileNotFoundError, NotADirectoryError) as error:
            failure = error
        except OSError as error:
            failure = error
            if saved is None:
                saved = error
    if saved is not None:
        raise saved
    raise failure


def execlpe(file, *args):
    execvpe(file, args[:-1], args[-1])


def _spawn(mode, file, args, env, search):
    if not isinstance(args, (tuple, list)):
        raise TypeError("argv must be a tuple or a list")
    if not args or not args[0]:
        raise ValueError("argv first element cannot be empty")
    if mode not in (P_WAIT, P_NOWAIT):
        raise ValueError("unsupported mode: %r" % (mode,))
    import subprocess
    if not search and not path.dirname(file):
        file = path.join(curdir, file)
    try:
        process = subprocess.Popen(list(args), executable=file, env=env)
    except OSError:
        if mode == P_NOWAIT:
            raise
        return 127
    if mode == P_NOWAIT:
        return process.pid
    return process.wait()


def spawnv(mode, file, args):
    """Execute file with arguments from args in a new process."""
    return _spawn(mode, file, args, None, False)


def spawnve(mode, file, args, env):
    return _spawn(mode, file, args, env, False)


def spawnvp(mode, file, args):
    return _spawn(mode, file, args, None, True)


def spawnvpe(mode, file, args, env):
    return _spawn(mode, file, args, env, True)


def spawnl(mode, file, *args):
    return spawnv(mode, file, args)


def spawnle(mode, file, *args):
    return spawnve(mode, file, args[:-1], args[-1])


def spawnlp(mode, file, *args):
    return spawnvp(mode, file, args)


def spawnlpe(mode, file, *args):
    return spawnvpe(mode, file, args[:-1], args[-1])


def wait():
    return waitpid(-1, 0)


def WIFEXITED(status):
    return status & 0x7F == 0


def WEXITSTATUS(status):
    return status >> 8 & 0xFF


def WTERMSIG(status):
    return status & 0x7F


def WIFSIGNALED(status):
    return status & 0x7F not in (0, 0x7F)


def WCOREDUMP(status):
    return bool(status & 0x80)


def WIFCONTINUED(status):
    return status == 0xFFFF


def WIFSTOPPED(status):
    return status & 0xFF == 0x7F


def WSTOPSIG(status):
    return status >> 8 & 0xFF


def waitstatus_to_exitcode(status):
    if WIFEXITED(status):
        return WEXITSTATUS(status)
    if WIFSIGNALED(status):
        return -WTERMSIG(status)
    raise ValueError("invalid wait status: %r" % (status,))


class _wrap_close:
    # Helper for popen() -- a proxy for a file whose close waits for the process
    def __init__(self, stream, process):
        self._stream = stream
        self._proc = process

    def close(self):
        self._stream.close()
        code = self._proc.wait()
        if code == 0:
            return None
        return code << 8 if code > 0 else code

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.close()

    def __getattr__(self, name):
        return getattr(self._stream, name)

    def __iter__(self):
        return iter(self._stream)


def popen(cmd, mode="r", buffering=-1):
    if not isinstance(cmd, str):
        raise TypeError("invalid cmd type (%s, expected string)" % type(cmd))
    if mode not in ("r", "w"):
        raise ValueError("invalid mode %r" % mode)
    if buffering == 0 or buffering is None:
        raise ValueError("popen() does not support unbuffered streams")
    import subprocess
    if mode == "r":
        process = subprocess.Popen(cmd, shell=True, text=True,
                                   stdout=subprocess.PIPE, bufsize=buffering)
        return _wrap_close(process.stdout, process)
    process = subprocess.Popen(cmd, shell=True, text=True,
                               stdin=subprocess.PIPE, bufsize=buffering)
    return _wrap_close(process.stdin, process)


def device_encoding(fd):
    return "UTF-8" if isatty(fd) else None


if _sys.platform == "linux":
    def sched_getaffinity(pid):
        return set(range(_posix.usable_cpu_count()))
