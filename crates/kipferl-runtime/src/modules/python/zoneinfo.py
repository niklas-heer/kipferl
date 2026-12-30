"""Time zones from the system's IANA database.

See https://docs.python.org/3.12/library/zoneinfo.html

This follows Lib/zoneinfo of CPython 3.12. Copyright (c) 2001-2023 Python
Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""

__all__ = [
    "ZoneInfo",
    "reset_tzpath",
    "available_timezones",
    "TZPATH",
    "ZoneInfoNotFoundError",
    "InvalidTZPathWarning",
]

import os
from datetime import datetime, timedelta, tzinfo
import _datetime as _native


class ZoneInfoNotFoundError(KeyError):
    """Exception raised when a ZoneInfo key is not found."""

    __module__ = "zoneinfo._common"

    def __str__(self):
        # The engine shows a KeyError like this, but not its subclasses.
        return repr(self.args[0]) if len(self.args) == 1 else super().__str__()


class InvalidTZPathWarning(RuntimeWarning):
    """Warning raised if an invalid path is specified in PYTHONTZPATH."""

    __module__ = "zoneinfo._tzpath"


_DEFAULT_PATH = (
    "/usr/share/zoneinfo",
    "/usr/lib/zoneinfo",
    "/usr/share/lib/zoneinfo",
    "/etc/zoneinfo",
)


def _path_from_environment():
    text = os.environ.get("PYTHONTZPATH")
    if text is None:
        return _DEFAULT_PATH
    paths = text.split(os.pathsep)
    absolute = tuple(path for path in paths if os.path.isabs(path))
    if len(absolute) != len(paths):
        import warnings
        invalid = [path for path in paths if not os.path.isabs(path)]
        warnings.warn("Invalid paths specified in PYTHONTZPATH environment variable. "
                      "Paths must be absolute but found the following relative paths:"
                      "\n    " + "\n    ".join(invalid),
                      InvalidTZPathWarning, stacklevel=2)
    return absolute


TZPATH = _path_from_environment()


def reset_tzpath(to=None):
    """Reset global TZPATH."""
    global TZPATH
    if to is None:
        TZPATH = _path_from_environment()
        return
    if isinstance(to, (str, bytes)):
        raise TypeError("tzpath must be a list or tuple, not %s: %r" % (type(to), to))
    relative = [path for path in to if not os.path.isabs(path)]
    if relative:
        raise ValueError("tzpaths should be absolute paths; found the following "
                         "relative paths:\n    " + "\n    ".join(relative))
    TZPATH = tuple(to)


def _check_key(key):
    if not isinstance(key, str):
        raise TypeError("expected str, bytes or os.PathLike object, not %s"
                        % type(key).__name__)
    if os.path.isabs(key):
        raise ValueError("ZoneInfo keys may not be absolute paths, got: " + key)
    normal = os.path.normpath(key)
    if len(normal) != len(key):
        raise ValueError("ZoneInfo keys must be normalized relative paths, got: " + key)
    if normal == ".." or normal.startswith("../"):
        raise ValueError("ZoneInfo keys must refer to subdirectories of TZPATH, got: "
                         + key)


def _find(key):
    _check_key(key)
    for path in TZPATH:
        full = os.path.join(path, key)
        if os.path.isfile(full):
            with open(full, "rb") as file:
                return file.read()
    raise ZoneInfoNotFoundError("No time zone found with key " + key)


_cache = {}
_offsets = {}


def _offset(seconds):
    if seconds not in _offsets:
        _offsets[seconds] = timedelta(seconds=seconds)
    return _offsets[seconds]


class ZoneInfo(tzinfo):
    def __new__(cls, key):
        zones = _cache.get(cls)
        if zones is None:
            zones = _cache[cls] = {}
        zone = zones.get(key) if isinstance(key, str) else None
        if zone is None:
            zone = cls.no_cache(key)
            zone._kipferl_origin = "cache"
            zones[key] = zone
        return zone

    @classmethod
    def no_cache(cls, key):
        """Get a new instance of ZoneInfo, bypassing the cache."""
        return cls._kipferl_make(key, _find(key))

    @classmethod
    def from_file(cls, fobj, /, key=None):
        """Create a ZoneInfo file from a file object."""
        self = cls._kipferl_make(key, fobj.read())
        self._kipferl_origin = "file"
        return self

    @classmethod
    def _kipferl_make(cls, key, data):
        self = object.__new__(cls)
        self._kipferl_key = key
        self._kipferl_origin = "key"
        self._kipferl_zone, self._kipferl_fixed = _native.load_zone(data)
        self._kipferl_last = None
        return self

    @classmethod
    def clear_cache(cls, *, only_keys=None):
        """Clear the ZoneInfo cache."""
        zones = _cache.get(cls, {})
        if only_keys is None:
            zones.clear()
        else:
            for key in only_keys:
                zones.pop(key, None)

    @property
    def key(self):
        return self._kipferl_key

    def _kipferl_find_period(self, dt):
        if dt is None:
            if not self._kipferl_fixed:
                return None
            return _native.at_local(self._kipferl_zone, 0, 0)
        if not isinstance(dt, datetime):
            raise TypeError("descriptor 'toordinal' for 'datetime.date' objects "
                            "doesn't apply to a '%s' object" % type(dt).__name__)
        # A datetime asks for offset, dst and name in turn.
        moment = (dt._kipferl_stamp, dt._kipferl_fold)
        if self._kipferl_last is None or self._kipferl_last[0] != moment:
            self._kipferl_last = (moment, _native.at_local(self._kipferl_zone, dt._kipferl_stamp, dt._kipferl_fold))
        return self._kipferl_last[1]

    def utcoffset(self, dt):
        """Retrieve a timedelta representing the UTC offset in a zone at the given datetime."""
        period = self._kipferl_find_period(dt)
        return None if period is None else _offset(period[0])

    def dst(self, dt):
        """Retrieve a timedelta representing the amount of DST applied in a zone at the given datetime."""
        period = self._kipferl_find_period(dt)
        return None if period is None else _offset(period[1])

    def tzname(self, dt):
        """Retrieve a string containing the abbreviation for the time zone that applies in a zone at a given datetime."""
        period = self._kipferl_find_period(dt)
        return None if period is None else period[2]

    def fromutc(self, dt):
        """Given a datetime with local time in UTC, retrieve an adjusted datetime in local time."""
        if not isinstance(dt, datetime):
            raise TypeError("fromutc() requires a datetime argument")
        if dt.tzinfo is not self:
            raise ValueError("dt.tzinfo is not self")
        offset, _, _, fold = _native.at_utc(self._kipferl_zone, dt._kipferl_stamp)
        dt += _offset(offset)
        return dt.replace(fold=1) if fold else dt

    def __str__(self):
        return self._kipferl_key if self._kipferl_key is not None else repr(self)

    def __repr__(self):
        name = type(self).__name__
        if self._kipferl_key is None:
            return "zoneinfo.%s.from_file(<unnamed>)" % name
        return "zoneinfo.%s(key=%r)" % (name, self._kipferl_key)

    def __reduce__(self):
        if self._kipferl_origin == "file":
            import pickle
            raise pickle.PicklingError("Cannot pickle a ZoneInfo file from a file stream.")
        return type(self)._unpickle, (self._kipferl_key, self._kipferl_origin == "cache")

    @classmethod
    def _unpickle(cls, key, from_cache, /):
        return cls(key) if from_cache else cls.no_cache(key)


def available_timezones():
    """Returns a set containing all available time zones."""
    found = set()
    for path in TZPATH:
        if not os.path.exists(path):
            continue
        for root, directories, files in os.walk(path):
            if root == path:
                for skipped in ("right", "posix"):
                    if skipped in directories:
                        directories.remove(skipped)
            for name in files:
                full = os.path.join(root, name)
                key = os.path.relpath(full, start=path)
                if key in found:
                    continue
                try:
                    with open(full, "rb") as file:
                        if file.read(4) == b"TZif":
                            found.add(key)
                except Exception:
                    pass
    found.discard("posixrules")
    return found
