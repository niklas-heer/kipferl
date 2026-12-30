"""This module provides various functions to manipulate time values."""

from _structseq import StructSequence as _StructSequence


class struct_time(_StructSequence):
    _title = "time.struct_time"
    _fields = ("tm_year", "tm_mon", "tm_mday", "tm_hour", "tm_min", "tm_sec",
               "tm_wday", "tm_yday", "tm_isdst")
    _extra = ("tm_zone", "tm_gmtoff")

    def __init__(self, values):
        values = tuple(values)
        if len(values) < 9:
            raise TypeError("time.struct_time() takes an at least 9-sequence "
                            "(%d-sequence given)" % len(values))
        if len(values) > 11:
            raise TypeError("time.struct_time() takes an at most 11-sequence "
                            "(%d-sequence given)" % len(values))
        rest = values[9:]
        _StructSequence.__init__(self, values[:9], {
            "tm_zone": rest[0] if rest else None,
            "tm_gmtoff": rest[1] if len(rest) > 1 else None,
        })


def _read_zones():
    global timezone, altzone, daylight, tzname
    timezone, altzone, tzname = _zones()
    daylight = int(timezone != altzone)


_read_zones()

_DAYS = ("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
_MONTHS = ("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep",
           "Oct", "Nov", "Dec")


def strftime(format, t=None):
    """Convert a time tuple to a string according to a format specification."""
    if not isinstance(format, str):
        raise TypeError("strftime() argument 1 must be str, not %s"
                        % type(format).__name__)
    if t is None:
        t = localtime()
    is_struct = isinstance(t, struct_time)
    return _strftime(format, _checked(t), t.tm_zone if is_struct else None,
                     t.tm_gmtoff if is_struct else None)


def asctime(t=None):
    """Convert a time tuple to a string, e.g. 'Sat Jun 06 16:26:11 1998'."""
    t = _checked(localtime() if t is None else t)
    return "%s %s%3d %02d:%02d:%02d %d" % (
        _DAYS[t[6]], _MONTHS[t[1] - 1], t[2], t[3], t[4], t[5], t[0])


def ctime(seconds=None):
    """Convert a time in seconds since the Epoch to a string in local time."""
    return asctime(localtime(seconds))


class _ClockInfo:
    def __init__(self, implementation, monotonic, adjustable, resolution):
        self.implementation = implementation
        self.monotonic = monotonic
        self.adjustable = adjustable
        self.resolution = resolution

    def __repr__(self):
        return ("namespace(implementation=%r, monotonic=%r, adjustable=%r, "
                "resolution=%r)" % (self.implementation, self.monotonic,
                                    self.adjustable, self.resolution))


def get_clock_info(name):
    """Get information of the specified clock."""
    if name == "time":
        return _ClockInfo("clock_gettime(CLOCK_REALTIME)", False, True,
                          clock_getres(CLOCK_REALTIME))
    if name in ("monotonic", "perf_counter"):
        return _ClockInfo("clock_gettime(CLOCK_MONOTONIC)", True, False,
                          clock_getres(CLOCK_MONOTONIC))
    if name == "process_time":
        return _ClockInfo("clock_gettime(CLOCK_PROCESS_CPUTIME_ID)", True,
                          False, clock_getres(CLOCK_PROCESS_CPUTIME_ID))
    if name == "thread_time":
        return _ClockInfo("clock_gettime(CLOCK_THREAD_CPUTIME_ID)", True,
                          False, clock_getres(CLOCK_THREAD_CPUTIME_ID))
    raise ValueError("unknown clock")
