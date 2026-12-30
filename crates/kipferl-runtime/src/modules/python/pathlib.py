"""Object-oriented filesystem paths.

Adapted from CPython 3.12; see LICENSE-PSF.txt. Windows paths are left out,
and a path is parsed once, by a native function, when it is created.
"""

import os
import posixpath
from posixpath import _kipferl_less as _less
from posixpath import _kipferl_parse as _parse

__all__ = ["PurePath", "PurePosixPath", "PureWindowsPath", "Path", "PosixPath",
           "WindowsPath"]


def __getattr__(name):
    if name == "io":
        import io
        globals()["io"] = io
        return io
    raise AttributeError("module %r has no attribute %r" % (__name__, name))


def _ignore_error(exception):
    import errno
    return exception.errno in (errno.ENOENT, errno.ENOTDIR, errno.EBADF, errno.ELOOP)


def _split_suffix(name):
    pieces = name.split(".")
    stem = ".".join(pieces[:-1])
    if not stem or not pieces[-1]:
        return name, ""
    return stem, "." + pieces[-1]


# ---------------------------------------------------------------------------
# Globbing helpers
# ---------------------------------------------------------------------------

def _make_selector(pattern_parts, case_sensitive):
    pat = pattern_parts[0]
    if not pat:
        return _TerminatingSelector()
    if pat == "**":
        index = 1
        while index < len(pattern_parts) and pattern_parts[index] == "**":
            index += 1
        child_parts = pattern_parts[index:]
        if "**" in child_parts:
            return _DoubleRecursiveWildcardSelector(child_parts, case_sensitive)
        return _RecursiveWildcardSelector(child_parts, case_sensitive)
    child_parts = pattern_parts[1:]
    if pat == "..":
        return _ParentSelector(child_parts, case_sensitive)
    if "**" in pat:
        raise ValueError(
            "Invalid pattern: '**' can only be an entire path component")
    return _WildcardSelector(child_parts, case_sensitive, pat)


class _TerminatingSelector:
    def _select_from(self, parent_path):
        yield parent_path


class _Selector:
    """A selector matches a specific glob pattern part against the children
    of a given path."""

    def __init__(self, child_parts, case_sensitive, pat=None):
        self.pat = [pat]
        self.ignore_case = case_sensitive is False
        if child_parts:
            self.successor = _make_selector(child_parts, case_sensitive)
            self.dironly = True
        else:
            self.successor = _TerminatingSelector()
            self.dironly = False

    def select_from(self, parent_path):
        if not parent_path.is_dir():
            return iter([])
        return self._select_from(parent_path)


class _ParentSelector(_Selector):
    def _select_from(self, parent_path):
        path = parent_path._make_child_relpath("..")
        for p in self.successor._select_from(path):
            yield p


class _WildcardSelector(_Selector):
    def _select_from(self, parent_path):
        from fnmatch import _match_parts
        try:
            entries = list(parent_path._scandir())
        except OSError:
            entries = []
        for entry in entries:
            if self.dironly:
                try:
                    if not entry.is_dir():
                        continue
                except OSError:
                    continue
            if _match_parts([entry.name], self.pat, self.ignore_case):
                path = parent_path._make_child_relpath(entry.name)
                if self.dironly:
                    for p in self.successor._select_from(path):
                        yield p
                else:
                    yield path


class _RecursiveWildcardSelector(_Selector):
    def _iterate_directories(self, parent_path):
        yield parent_path
        for dirpath, dirnames, _files in parent_path.walk():
            for dirname in dirnames:
                yield dirpath._make_child_relpath(dirname)

    def _select_from(self, parent_path):
        for starting_point in self._iterate_directories(parent_path):
            for p in self.successor._select_from(starting_point):
                yield p


class _DoubleRecursiveWildcardSelector(_RecursiveWildcardSelector):
    """
    Like _RecursiveWildcardSelector, but also de-duplicates results from
    successive selectors. This is necessary if the pattern contains
    multiple non-adjacent '**' segments.
    """

    def _select_from(self, parent_path):
        yielded = set()
        for starting_point in self._iterate_directories(parent_path):
            for p in self.successor._select_from(starting_point):
                if p not in yielded:
                    yielded.add(p)
                    yield p


# ---------------------------------------------------------------------------
# Public API
# ---------------------------------------------------------------------------

class _PathParents:
    """This object provides sequence-like access to the logical ancestors
    of a path.  Don't try to construct it yourself."""

    def __init__(self, path):
        self._path = path

    def __len__(self):
        return len(self._path._tail)

    def __getitem__(self, index):
        length = len(self)
        if isinstance(index, slice):
            return tuple([self[i] for i in list(range(length))[index]])
        if index >= length or index < -length:
            raise IndexError(index)
        if index < 0:
            index += length
        path = self._path
        return path._from_parsed_parts(path._root, path._tail[:length - index - 1])

    def __iter__(self):
        return iter([self[index] for index in range(len(self))])

    def __contains__(self, value):
        return value in list(self)

    def __repr__(self):
        return "<%s.parents>" % type(self._path).__name__


class PurePath(os.PathLike):
    """Base class for manipulating paths without I/O."""

    _flavour = posixpath
    drive = ""

    def __new__(cls, *args, **kwargs):
        if cls is PurePath:
            cls = PurePosixPath
        elif cls is Path:
            cls = PosixPath
        return object.__new__(cls)

    def __init__(self, *args):
        paths = []
        for arg in args:
            if isinstance(arg, PurePath):
                paths.append(arg._str)
                continue
            try:
                path = os.fspath(arg)
            except TypeError:
                path = arg
            if not isinstance(path, str):
                raise TypeError(
                    "argument should be a str or an os.PathLike "
                    "object where __fspath__ returns a str, "
                    "not %r" % type(path).__name__)
            paths.append(path)
        self._str, self._root, self._tail = _parse(paths)

    def with_segments(self, *pathsegments):
        """Construct a new path object from any number of path-like objects.
        Subclasses may override this method to customize how new path objects
        are created from methods like `iterdir()`.
        """
        return type(self)(*pathsegments)

    def _from_parsed_parts(self, root, tail):
        return self.with_segments(root + "/".join(tail))

    def __reduce__(self):
        return (type(self), self.parts)

    def __str__(self):
        return self._str

    def __fspath__(self):
        return self._str

    def as_posix(self):
        return self._str

    def __bytes__(self):
        return os.fsencode(self._str)

    def __repr__(self):
        return "%s(%r)" % (type(self).__name__, self._str)

    def as_uri(self):
        """Return the path as a 'file' URI."""
        if not self.is_absolute():
            raise ValueError("relative path can't be expressed as a file URI")
        safe = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_.-~/"
        safe = set(list(safe))
        return "file://" + "".join(
            [chr(byte) if byte in safe else "%%%02X" % byte
             for byte in os.fsencode(self._str)])

    def __eq__(self, other):
        if not isinstance(other, PurePath):
            return NotImplemented
        return self._str == other._str

    def __ne__(self, other):
        if not isinstance(other, PurePath):
            return NotImplemented
        return self._str != other._str

    def __hash__(self):
        return hash(self._str)

    def __lt__(self, other):
        if not isinstance(other, PurePath):
            return NotImplemented
        return _less(self._str, other._str)

    def __le__(self, other):
        if not isinstance(other, PurePath):
            return NotImplemented
        return not _less(other._str, self._str)

    def __gt__(self, other):
        if not isinstance(other, PurePath):
            return NotImplemented
        return _less(other._str, self._str)

    def __ge__(self, other):
        if not isinstance(other, PurePath):
            return NotImplemented
        return not _less(self._str, other._str)

    @property
    def root(self):
        """The root of the path, if any."""
        return self._root

    @property
    def anchor(self):
        """The concatenation of the drive and root, or ''."""
        return self._root

    @property
    def name(self):
        """The final path component, if any."""
        tail = self._tail
        return tail[-1] if tail else ""

    @property
    def suffix(self):
        """The final component's last suffix, including the period, if any."""
        return _split_suffix(self.name)[1]

    @property
    def suffixes(self):
        """A list of the final component's suffixes, if any."""
        name = self.name
        if name.endswith("."):
            return []
        name = name.lstrip(".")
        return ["." + suffix for suffix in name.split(".")[1:]]

    @property
    def stem(self):
        """The final path component, minus its last suffix."""
        return _split_suffix(self.name)[0]

    def with_name(self, name):
        """Return a new path with the file name changed."""
        if not self.name:
            raise ValueError("%r has an empty name" % (self,))
        if not name or "/" in name or name == ".":
            raise ValueError("Invalid name %r" % (name,))
        return self._from_parsed_parts(self._root, self._tail[:-1] + [name])

    def with_stem(self, stem):
        """Return a new path with the stem changed."""
        return self.with_name(stem + self.suffix)

    def with_suffix(self, suffix):
        """Return a new path with the file suffix changed.  If the path
        has no suffix, add given suffix.  If the given suffix is an empty
        string, remove the suffix from the path.
        """
        if "/" in suffix:
            raise ValueError("Invalid suffix %r" % (suffix,))
        if suffix and not suffix.startswith(".") or suffix == ".":
            raise ValueError("Invalid suffix %r" % (suffix,))
        name = self.name
        if not name:
            raise ValueError("%r has an empty name" % (self,))
        old_suffix = self.suffix
        if old_suffix:
            name = name[:-len(old_suffix)]
        return self._from_parsed_parts(self._root,
                                       self._tail[:-1] + [name + suffix])

    def relative_to(self, other, *_deprecated, walk_up=False):
        """Return the relative path to another path identified by the passed
        arguments.  If the operation is not possible (because this is not
        related to the other path), raise ValueError.

        The *walk_up* parameter controls whether `..` may be used to resolve
        the path.
        """
        other = self.with_segments(other, *_deprecated)
        step = 0
        for path in [other] + list(other.parents):
            if self.is_relative_to(path):
                parts = [".."] * step + self._tail[len(path._tail):]
                return self.with_segments(*parts)
            if not walk_up:
                raise ValueError("%r is not in the subpath of %r"
                                 % (self._str, other._str))
            if path.name == "..":
                raise ValueError("'..' segment in %r cannot be walked"
                                 % (other._str,))
            step += 1
        raise ValueError("%r and %r have different anchors"
                         % (self._str, other._str))

    def is_relative_to(self, other, *_deprecated):
        """Return True if the path is relative to another path or False."""
        other = self.with_segments(other, *_deprecated)
        size = len(other._tail)
        if self._root != other._root:
            return False
        if size > len(self._tail):
            return False
        return self._tail[:size] == other._tail

    @property
    def parts(self):
        """The components of the path as a tuple."""
        if self._root:
            return tuple([self._root] + self._tail)
        return tuple(self._tail)

    def joinpath(self, *pathsegments):
        """Combine this path with one or several arguments, and return a
        new path representing either a subpath (if all arguments are relative
        paths) or a totally different path (if one of the arguments is
        anchored).
        """
        return self.with_segments(self, *pathsegments)

    def __truediv__(self, key):
        try:
            return self.joinpath(key)
        except TypeError:
            return NotImplemented

    def __rtruediv__(self, key):
        try:
            return self.with_segments(key, self)
        except TypeError:
            return NotImplemented

    @property
    def parent(self):
        """The logical parent of the path."""
        if not self._tail:
            return self
        return self._from_parsed_parts(self._root, self._tail[:-1])

    @property
    def parents(self):
        """A sequence of this path's logical parents."""
        return _PathParents(self)

    def is_absolute(self):
        """True if the path is absolute."""
        return self._root != ""

    def is_reserved(self):
        return False

    def match(self, path_pattern, *, case_sensitive=None):
        """Return True if this path matches the given pattern."""
        if not isinstance(path_pattern, PurePath):
            path_pattern = self.with_segments(path_pattern)
        if not path_pattern._root and not path_pattern._tail:
            raise ValueError("empty pattern")
        if path_pattern._root and (
                self._root != path_pattern._root
                or len(self._tail) != len(path_pattern._tail)):
            return False
        from fnmatch import _match_parts
        return _match_parts(self._tail, path_pattern._tail,
                            case_sensitive is False)


class PurePosixPath(PurePath):
    """PurePath subclass for non-Windows systems."""


class PureWindowsPath(PurePath):
    def __new__(cls, *args, **kwargs):
        raise NotImplementedError("Kipferl does not support Windows paths")


class Path(PurePath):
    """PurePath subclass that can make system calls."""

    def stat(self, *, follow_symlinks=True):
        return os.stat(self._str, follow_symlinks=follow_symlinks)

    def lstat(self):
        return os.lstat(self._str)

    def _mode(self, follow_symlinks=True):
        # The mode, or None when the path does not exist or cannot.
        try:
            return self.stat(follow_symlinks=follow_symlinks).st_mode
        except OSError as error:
            if not _ignore_error(error):
                raise
        except ValueError:
            pass
        return None

    def exists(self, *, follow_symlinks=True):
        """Whether this path exists."""
        return self._mode(follow_symlinks) is not None

    def _is(self, test, follow_symlinks=True):
        mode = self._mode(follow_symlinks)
        return mode is not None and test(mode)

    def is_dir(self):
        """Whether this path is a directory."""
        import stat
        return self._is(stat.S_ISDIR)

    def is_file(self):
        """Whether this path is a regular file or a link to one."""
        import stat
        return self._is(stat.S_ISREG)

    def is_mount(self):
        return posixpath.ismount(self)

    def is_symlink(self):
        import stat
        return self._is(stat.S_ISLNK, False)

    def is_junction(self):
        return False

    def is_block_device(self):
        import stat
        return self._is(stat.S_ISBLK)

    def is_char_device(self):
        import stat
        return self._is(stat.S_ISCHR)

    def is_fifo(self):
        import stat
        return self._is(stat.S_ISFIFO)

    def is_socket(self):
        import stat
        return self._is(stat.S_ISSOCK)

    def samefile(self, other_path):
        """Return whether other_path is the same or not as this file."""
        status = self.stat()
        if not isinstance(other_path, PurePath):
            other_path = self.with_segments(other_path)
        return posixpath.samestat(status, other_path.stat())

    def open(self, mode="r", buffering=-1, encoding=None, errors=None,
             newline=None):
        """Open the file pointed to by this path and return a file object, as
        the built-in open() function does.
        """
        import io
        return io.open(self, mode, buffering, encoding, errors, newline)

    def read_bytes(self):
        """Open the file in bytes mode, read it, and close the file."""
        with self.open(mode="rb") as f:
            return f.read()

    def read_text(self, encoding=None, errors=None):
        """Open the file in text mode, read it, and close the file."""
        with self.open(mode="r", encoding=encoding, errors=errors) as f:
            return f.read()

    def write_bytes(self, data):
        """Open the file in bytes mode, write to it, and close the file."""
        # type-check before truncating the file
        if isinstance(data, str):
            raise TypeError("memoryview: a bytes-like object is required, "
                            "not 'str'")
        with self.open(mode="wb") as f:
            return f.write(data)

    def write_text(self, data, encoding=None, errors=None, newline=None):
        """Open the file in text mode, write to it, and close the file."""
        if not isinstance(data, str):
            raise TypeError("data must be str, not %s" % type(data).__name__)
        with self.open(mode="w", encoding=encoding, errors=errors,
                       newline=newline) as f:
            return f.write(data)

    def iterdir(self):
        """Yield path objects of the directory contents.

        The children are yielded in arbitrary order, and the
        special entries '.' and '..' are not included.
        """
        for name in os.listdir(self._str):
            yield self._make_child_relpath(name)

    def _scandir(self):
        return os.scandir(self._str)

    def _make_child_relpath(self, name):
        if self._tail:
            return self.with_segments(self._str + "/" + name)
        if self._str != ".":
            return self.with_segments(self._str + name)
        return self.with_segments(name)

    def _pattern_parts(self, pattern):
        text, root, parts = _parse([os.fspath(pattern)])
        if root:
            raise NotImplementedError("Non-relative patterns are unsupported")
        if pattern and pattern[-1] == "/":
            parts.append("")
        return parts

    def glob(self, pattern, *, case_sensitive=None):
        """Iterate over this subtree and yield all existing files (of any
        kind, including directories) matching the given relative pattern.
        """
        if not pattern:
            raise ValueError("Unacceptable pattern: %r" % (pattern,))
        parts = self._pattern_parts(pattern)
        for p in _make_selector(parts, case_sensitive).select_from(self):
            yield p

    def rglob(self, pattern, *, case_sensitive=None):
        """Recursively yield all existing files (of any kind, including
        directories) matching the given relative pattern, anywhere in
        this subtree.
        """
        parts = ["**"] + self._pattern_parts(pattern)
        for p in _make_selector(parts, case_sensitive).select_from(self):
            yield p

    def walk(self, top_down=True, on_error=None, follow_symlinks=False):
        """Walk the directory tree from this directory, similar to os.walk()."""
        paths = [self]
        while paths:
            path = paths.pop()
            if isinstance(path, tuple):
                yield path
                continue
            try:
                entries = path._scandir()
            except OSError as error:
                if on_error is not None:
                    on_error(error)
                continue
            dirnames = []
            filenames = []
            for entry in entries:
                try:
                    is_dir = entry.is_dir(follow_symlinks=follow_symlinks)
                except OSError:
                    is_dir = False
                if is_dir:
                    dirnames.append(entry.name)
                else:
                    filenames.append(entry.name)
            if top_down:
                yield path, dirnames, filenames
            else:
                paths.append((path, dirnames, filenames))
            for name in reversed(dirnames):
                paths.append(path._make_child_relpath(name))

    def __enter__(self):
        return self

    def __exit__(self, t, v, tb):
        pass

    @classmethod
    def cwd(cls):
        """Return a new path pointing to the current working directory."""
        return cls().absolute()

    @classmethod
    def home(cls):
        """Return a new path pointing to the user's home directory."""
        return cls("~").expanduser()

    def absolute(self):
        """Return an absolute version of this path by prepending the current
        working directory. No normalization or symlink resolution is performed.
        """
        if self.is_absolute():
            return self
        return self.with_segments(os.getcwd(), self)

    def resolve(self, strict=False):
        """Make the path absolute, resolving all symlinks on the way and also
        normalizing it.
        """
        try:
            resolved = posixpath.realpath(self._str, strict=strict)
        except OSError as error:
            import errno
            if error.errno == errno.ELOOP:
                raise RuntimeError("Symlink loop from %r" % (error.filename,))
            raise
        path = self.with_segments(resolved)
        # In non-strict mode, realpath() doesn't raise on symlink loops.
        if not strict:
            try:
                path.stat()
            except OSError as error:
                import errno
                if error.errno == errno.ELOOP:
                    raise RuntimeError("Symlink loop from %r"
                                       % (error.filename,))
        return path

    def owner(self):
        """Return the login name of the file owner."""
        import pwd
        return pwd.getpwuid(self.stat().st_uid).pw_name

    def group(self):
        """Return the group name of the file gid."""
        import grp
        return grp.getgrgid(self.stat().st_gid).gr_name

    def readlink(self):
        """Return the path to which the symbolic link points."""
        return self.with_segments(os.readlink(self._str))

    def touch(self, mode=0o666, exist_ok=True):
        """Create this file with the given access mode, if it doesn't exist."""
        if exist_ok:
            # First try to bump modification time
            try:
                os.utime(self._str, None)
                return
            except OSError:
                pass
        flags = os.O_CREAT | os.O_WRONLY
        if not exist_ok:
            flags |= os.O_EXCL
        os.close(os.open(self, flags, mode))

    def mkdir(self, mode=0o777, parents=False, exist_ok=False):
        """Create a new directory at this given path."""
        try:
            os.mkdir(self, mode)
        except FileNotFoundError:
            if not parents or self.parent == self:
                raise
            self.parent.mkdir(parents=True, exist_ok=True)
            self.mkdir(mode, parents=False, exist_ok=exist_ok)
        except OSError:
            # Cannot rely on checking for EEXIST, since the operating system
            # could give priority to other errors like EACCES or EROFS
            if not exist_ok or not self.is_dir():
                raise

    def chmod(self, mode, *, follow_symlinks=True):
        """Change the permissions of the path, like os.chmod()."""
        os.chmod(self, mode, follow_symlinks=follow_symlinks)

    def lchmod(self, mode):
        self.chmod(mode, follow_symlinks=False)

    def unlink(self, missing_ok=False):
        """Remove this file or link. If the path is a directory, use rmdir()."""
        try:
            os.unlink(self)
        except FileNotFoundError:
            if not missing_ok:
                raise

    def rmdir(self):
        """Remove this directory.  The directory must be empty."""
        os.rmdir(self)

    def rename(self, target):
        """Rename this path to the target path and return the new path."""
        os.rename(self, target)
        return self.with_segments(target)

    def replace(self, target):
        """Rename this path to the target path, overwriting if that exists."""
        os.replace(self, target)
        return self.with_segments(target)

    def symlink_to(self, target, target_is_directory=False):
        """Make this path a symlink pointing to the target path."""
        os.symlink(target, self, target_is_directory)

    def hardlink_to(self, target):
        """Make this path a hard link pointing to the same file as *target*."""
        os.link(target, self)

    def expanduser(self):
        """Return a new path with expanded ~ and ~user constructs."""
        if not self._root and self._tail and self._tail[0][:1] == "~":
            homedir = posixpath.expanduser(self._tail[0])
            if homedir[:1] == "~":
                raise RuntimeError("Could not determine home directory.")
            return self.with_segments(homedir, *self._tail[1:])
        return self


class PosixPath(Path):
    """Path subclass for non-Windows systems."""


class WindowsPath(Path):
    def __new__(cls, *args, **kwargs):
        raise NotImplementedError("cannot instantiate %r on your system"
                                  % cls.__name__)


# Path has one base here. In CPython these two have a second one.
PurePosixPath.register(PosixPath)
PureWindowsPath.register(WindowsPath)
