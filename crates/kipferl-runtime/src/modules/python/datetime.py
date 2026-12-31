"""Concrete date/time and related types.

See https://docs.python.org/3.12/library/datetime.html

The classes follow Lib/_pydatetime.py of CPython 3.12 and raise the errors of
Modules/_datetimemodule.c. Copyright (c) 2001-2023 Python Software Foundation;
All Rights Reserved. See LICENSE-PSF.txt.
"""

__all__ = ("date", "datetime", "time", "timedelta", "timezone", "tzinfo",
           "MINYEAR", "MAXYEAR", "UTC")

import time as _time
import _datetime as _native
from _structseq import StructSequence as _StructSequence

MINYEAR = 1
MAXYEAR = 9999

_DAY = 86400000000
_EPOCH_STAMP = 719162 * _DAY
_MONTHNAMES = (None, "Jan", "Feb", "Mar", "Apr", "May", "Jun",
               "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")
_DAYNAMES = ("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
_PLAIN = (int, float, bool, str, bytes, list, tuple, dict, set, type(None))
_SEQUENCES = (str, bytes, list, tuple)
_OURS = ("timedelta", "date", "datetime", "time", "timezone", "tzinfo")


def _type_name(value):
    cls = type(value)
    if cls.__module__ == "datetime" and cls.__name__ in _OURS:
        return "datetime." + cls.__name__
    return cls.__name__


def _refuse(operator, left, right):
    if operator == "*" and (type(left) in _SEQUENCES or type(right) in _SEQUENCES):
        raise TypeError("can't multiply sequence by non-int of type '%s'"
                        % _type_name(left if type(right) in _SEQUENCES else right))
    if operator == "+" and type(left) is str:
        raise TypeError('can only concatenate str (not "%s") to str' % _type_name(right))
    # Leave the decision to `right` unless it is a type that never helps.
    if type(right) in _PLAIN or type(right).__name__ in _OURS:
        raise TypeError("unsupported operand type(s) for %s: '%s' and '%s'"
                        % (operator, _type_name(left), _type_name(right)))
    return NotImplemented


def _refuse_order(operator, left, right):
    if type(right) in _PLAIN or type(right).__name__ in _OURS:
        raise TypeError("'%s' not supported between instances of '%s' and '%s'"
                        % (operator, _type_name(left), _type_name(right)))
    return NotImplemented


def _state(kind, value, length, place, first, last):
    # A pickled value is one string of bytes. Python 2 gives it as text.
    if not isinstance(value, (bytes, str)) or len(value) != length:
        return None
    is_text = isinstance(value, str)
    if not first <= (ord(value[place]) if is_text else value[place]) & 127 <= last:
        return None
    if is_text:
        try:
            value = value.encode("latin-1")
        except UnicodeEncodeError:
            raise ValueError("Failed to encode latin1 string when unpickling a %s object. "
                             "pickle.load(data, encoding='latin1') is assumed." % kind) from None
    return value


def _state_of_time(value):
    # The six bytes of a time in the state.
    return (value._kipferl_hour, value._kipferl_minute, value._kipferl_second, value._kipferl_microsecond >> 16,
            value._kipferl_microsecond >> 8 & 255, value._kipferl_microsecond & 255)


def _state_arguments(value, state):
    return (state,) if value._kipferl_tzinfo is None else (state, value._kipferl_tzinfo)


def _check_state_tzinfo(tz):
    if tz is not None and not isinstance(tz, tzinfo):
        raise TypeError("bad tzinfo state arg")


def _check_tzinfo(tz):
    if tz is not None and not isinstance(tz, tzinfo):
        raise TypeError("tzinfo argument must be None or of a tzinfo subclass, "
                        "not type '%s'" % _type_name(tz))


def _zone_for_format(value, format):
    """The offset and the name of a time zone. A tzinfo gets one call for each code, in the order of the format."""
    offset = name = None
    codes = format.replace("%%", "  ")
    for _, code in sorted([(codes.find(code), code) for code in ("%z", "%:z", "%Z") if code in codes]):
        if code == "%Z":
            name = value.tzname()
        else:
            offset = value.utcoffset()
    return offset, name


def _check_name(name):
    if name is not None and not isinstance(name, str):
        raise TypeError("tzinfo.tzname() must return None or a string, not '%s'"
                        % _type_name(name))
    return name


def _check_offset(name, offset, constructor=False):
    if offset is None:
        return None
    if not isinstance(offset, timedelta):
        raise TypeError("tzinfo.%s() must return None or timedelta, not '%s'"
                        % (name, _type_name(offset)))
    if not -1 <= offset._kipferl_days <= 0 or offset._kipferl_state == (-1, 0, 0):
        raise ValueError("offset must be a timedelta strictly between "
                         "-timedelta(hours=24) and timedelta(hours=24)%s."
                         % (", not %r" % (offset,) if constructor else ""))
    return offset


def _offset_micros(offset):
    return (offset._kipferl_days * 86400 + offset._kipferl_seconds) * 1000000 + offset._kipferl_microseconds


def _zone_from(offset):
    # The offset of an ISO string: whole seconds and microseconds.
    if offset is None:
        return None
    if offset[0] == 0:
        return timezone.utc
    return timezone(timedelta(0, offset[0], offset[1]))


def _delta(state):
    self = object.__new__(timedelta)
    self._kipferl_days, self._kipferl_seconds, self._kipferl_microseconds = state
    self._kipferl_state = state
    return self


class timedelta:
    """Difference between two datetime values."""

    def __new__(cls, days=0, seconds=0, microseconds=0,
                milliseconds=0, minutes=0, hours=0, weeks=0):
        self = object.__new__(cls)
        state = _native.total((microseconds, milliseconds, seconds, minutes,
                               hours, days, weeks))
        self._kipferl_days, self._kipferl_seconds, self._kipferl_microseconds = state
        self._kipferl_state = state
        return self

    def __repr__(self):
        parts = []
        if self._kipferl_days:
            parts.append("days=%d" % self._kipferl_days)
        if self._kipferl_seconds:
            parts.append("seconds=%d" % self._kipferl_seconds)
        if self._kipferl_microseconds:
            parts.append("microseconds=%d" % self._kipferl_microseconds)
        return "%s(%s)" % (_type_name(self), ", ".join(parts) or "0")

    def __str__(self):
        minutes, seconds = divmod(self._kipferl_seconds, 60)
        hours, minutes = divmod(minutes, 60)
        text = "%d:%02d:%02d" % (hours, minutes, seconds)
        if self._kipferl_days:
            plural = "" if abs(self._kipferl_days) == 1 else "s"
            text = "%d day%s, %s" % (self._kipferl_days, plural, text)
        if self._kipferl_microseconds:
            text += ".%06d" % self._kipferl_microseconds
        return text

    def total_seconds(self):
        """Total seconds in the duration."""
        return _native.ratio(self._kipferl_state, 1000000)

    @property
    def days(self):
        """days"""
        return self._kipferl_days

    @property
    def seconds(self):
        """seconds"""
        return self._kipferl_seconds

    @property
    def microseconds(self):
        """microseconds"""
        return self._kipferl_microseconds

    def __add__(self, other):
        if isinstance(other, timedelta):
            return timedelta(self._kipferl_days + other._kipferl_days,
                             self._kipferl_seconds + other._kipferl_seconds,
                             self._kipferl_microseconds + other._kipferl_microseconds)
        if isinstance(other, date):
            return NotImplemented
        return _refuse("+", self, other)

    def __radd__(self, other):
        return _refuse("+", other, self)

    def __sub__(self, other):
        if isinstance(other, timedelta):
            return timedelta(self._kipferl_days - other._kipferl_days,
                             self._kipferl_seconds - other._kipferl_seconds,
                             self._kipferl_microseconds - other._kipferl_microseconds)
        return _refuse("-", self, other)

    def __rsub__(self, other):
        return _refuse("-", other, self)

    def __neg__(self):
        return timedelta(-self._kipferl_days, -self._kipferl_seconds, -self._kipferl_microseconds)

    def __pos__(self):
        return _delta(self._kipferl_state)

    def __abs__(self):
        return -self if self._kipferl_days < 0 else _delta(self._kipferl_state)

    def __mul__(self, other):
        if isinstance(other, (int, float, bool)):
            return _delta(_native.multiply(self._kipferl_state, other))
        return _refuse("*", self, other)

    def __rmul__(self, other):
        if isinstance(other, (int, float, bool)):
            return _delta(_native.multiply(self._kipferl_state, other))
        return _refuse("*", other, self)

    def __floordiv__(self, other):
        if isinstance(other, timedelta):
            return _native.floor(self._kipferl_state, other._kipferl_state)[0]
        if isinstance(other, (int, bool)):
            return _delta(_native.floor(self._kipferl_state, other))
        return _refuse("//", self, other)

    def __truediv__(self, other):
        if isinstance(other, timedelta):
            return _native.ratio(self._kipferl_state, other._kipferl_state)
        if isinstance(other, (int, float, bool)):
            return _delta(_native.divide(self._kipferl_state, other))
        return _refuse("/", self, other)

    def __mod__(self, other):
        if isinstance(other, timedelta):
            if not other:
                raise ZeroDivisionError("integer modulo by zero")
            return _delta(_native.floor(self._kipferl_state, other._kipferl_state)[1])
        return _refuse("%", self, other)

    def __divmod__(self, other):
        if isinstance(other, timedelta):
            quotient, rest = _native.floor(self._kipferl_state, other._kipferl_state)
            return quotient, _delta(rest)
        return _refuse("divmod()", self, other)

    def __eq__(self, other):
        if isinstance(other, timedelta):
            return self._kipferl_state == other._kipferl_state
        return NotImplemented

    def __lt__(self, other):
        if isinstance(other, timedelta):
            return self._kipferl_state < other._kipferl_state
        return _refuse_order("<", self, other)

    def __le__(self, other):
        if isinstance(other, timedelta):
            return not other._kipferl_state < self._kipferl_state
        return _refuse_order("<=", self, other)

    def __gt__(self, other):
        if isinstance(other, timedelta):
            return other._kipferl_state < self._kipferl_state
        return _refuse_order(">", self, other)

    def __ge__(self, other):
        if isinstance(other, timedelta):
            return not self._kipferl_state < other._kipferl_state
        return _refuse_order(">=", self, other)

    def __hash__(self):
        return hash(self._kipferl_state)

    def __bool__(self):
        return self._kipferl_state != (0, 0, 0)

    def __reduce__(self):
        return (type(self), self._kipferl_state)


timedelta.min = timedelta(-999999999)
timedelta.max = timedelta(days=999999999, hours=23, minutes=59, seconds=59,
                          microseconds=999999)
timedelta.resolution = timedelta(microseconds=1)


class date:
    """date(year, month, day) --> date object"""

    def __new__(cls, year=..., month=..., day=...):
        if month is ...:
            state = _state("date", year, 4, 2, 1, 12)
            if state is not None:
                year, month, day = state[0] * 256 + state[1], state[2], state[3]
        self = object.__new__(cls)
        self._kipferl_year, self._kipferl_month, self._kipferl_day, self._kipferl_ordinal = _native.check_date(
            year, month, day)
        return self

    @classmethod
    def fromtimestamp(cls, timestamp):
        """Create a date from a POSIX timestamp."""
        if isinstance(timestamp, float) and timestamp == timestamp:
            timestamp = timestamp // 1
        fields = _native.from_seconds(timestamp, False)
        return cls(fields[0], fields[1], fields[2])

    @classmethod
    def today(cls):
        """Current date or datetime:  same as self.__class__.fromtimestamp(time.time())."""
        return cls.fromtimestamp(_time.time())

    @classmethod
    def fromordinal(cls, ordinal):
        """int -> date corresponding to a proleptic Gregorian ordinal."""
        year, month, day = _native.civil(ordinal)
        return cls(year, month, day)

    @classmethod
    def fromisoformat(cls, date_string):
        """Construct a date from a string in ISO 8601 format."""
        if not isinstance(date_string, str):
            raise TypeError("fromisoformat: argument must be str")
        fields = _native.parse_date(date_string)
        if fields is None:
            raise ValueError("Invalid isoformat string: %r" % (date_string,))
        return cls(*fields)

    @classmethod
    def fromisocalendar(cls, year, week, day):
        """Construct a date from the ISO year, week number and weekday."""
        return cls(*_native.from_iso_week(year, week, day))

    def __repr__(self):
        return "%s(%d, %d, %d)" % (_type_name(self), self._kipferl_year, self._kipferl_month,
                                   self._kipferl_day)

    def ctime(self):
        """Return ctime() style string."""
        return "%s %s %2d 00:00:00 %04d" % (
            _DAYNAMES[self.weekday()], _MONTHNAMES[self._kipferl_month], self._kipferl_day,
            self._kipferl_year)

    def strftime(self, format):
        """format -> strftime() style string."""
        if not isinstance(format, str):
            raise TypeError("strftime() argument 1 must be str, not %s"
                            % _type_name(format))
        return _native.strftime(format, (self._kipferl_year, self._kipferl_month, self._kipferl_day),
                                (0, 0, 0, 0), None, None)

    def __format__(self, format):
        if not isinstance(format, str):
            raise TypeError("__format__() argument 1 must be str, not %s"
                            % _type_name(format))
        if format:
            return self.strftime(format)
        return str(self)

    def isoformat(self):
        """Return string in ISO 8601 format, YYYY-MM-DD."""
        return _native.format_date(self._kipferl_year, self._kipferl_month, self._kipferl_day)

    def __str__(self):
        return self.isoformat()

    @property
    def year(self):
        return self._kipferl_year

    @property
    def month(self):
        return self._kipferl_month

    @property
    def day(self):
        return self._kipferl_day

    def timetuple(self):
        """Return time tuple, compatible with time.localtime()."""
        return self._kipferl_struct_time((0, 0, 0), -1)

    def _kipferl_struct_time(self, clock, dst):
        return _time.struct_time((
            self._kipferl_year, self._kipferl_month, self._kipferl_day, clock[0], clock[1], clock[2],
            date.weekday(self), _native.day_of_year(self._kipferl_year, self._kipferl_month, self._kipferl_day), dst))

    def toordinal(self):
        """Return proleptic Gregorian ordinal.  January 1 of year 1 is day 1."""
        return self._kipferl_ordinal

    def replace(self, year=..., month=..., day=...):
        """Return date with new specified fields."""
        return type(self)(self._kipferl_year if year is ... else year,
                          self._kipferl_month if month is ... else month,
                          self._kipferl_day if day is ... else day)

    def weekday(self):
        """Return the day of the week represented by the date.
        Monday == 0 ... Sunday == 6"""
        return (self._kipferl_ordinal + 6) % 7

    def isoweekday(self):
        """Return the day of the week represented by the date.
        Monday == 1 ... Sunday == 7"""
        return self._kipferl_ordinal % 7 or 7

    def isocalendar(self):
        """Return a named tuple containing ISO year, week number, and weekday."""
        return IsoCalendarDate(*_native.iso_week(self._kipferl_year, self._kipferl_ordinal))

    def __eq__(self, other):
        if isinstance(other, datetime):
            return NotImplemented
        if isinstance(other, date):
            return self._kipferl_ordinal == other._kipferl_ordinal
        return NotImplemented

    def _kipferl_other_ordinal(self, operator, other):
        if isinstance(other, datetime):
            raise TypeError("can't compare datetime.datetime to datetime.date")
        if isinstance(other, date):
            return other._kipferl_ordinal
        return _refuse_order(operator, self, other)

    def __lt__(self, other):
        ordinal = self._kipferl_other_ordinal("<", other)
        return ordinal if ordinal is NotImplemented else self._kipferl_ordinal < ordinal

    def __le__(self, other):
        ordinal = self._kipferl_other_ordinal("<=", other)
        return ordinal if ordinal is NotImplemented else self._kipferl_ordinal <= ordinal

    def __gt__(self, other):
        ordinal = self._kipferl_other_ordinal(">", other)
        return ordinal if ordinal is NotImplemented else self._kipferl_ordinal > ordinal

    def __ge__(self, other):
        ordinal = self._kipferl_other_ordinal(">=", other)
        return ordinal if ordinal is NotImplemented else self._kipferl_ordinal >= ordinal

    def __hash__(self):
        return hash(self._kipferl_ordinal)

    def _kipferl_add_days(self, days):
        ordinal = self._kipferl_ordinal + days
        if not 0 < ordinal <= 3652059:
            raise OverflowError("date value out of range")
        return type(self)(*_native.civil(ordinal))

    def __add__(self, other):
        if isinstance(other, timedelta):
            return self._kipferl_add_days(other._kipferl_days)
        return _refuse("+", self, other)

    def __radd__(self, other):
        if isinstance(other, timedelta):
            return self + other
        return _refuse("+", other, self)

    def __sub__(self, other):
        if isinstance(other, timedelta):
            return self._kipferl_add_days(-other._kipferl_days)
        if isinstance(other, date) and not isinstance(other, datetime):
            return timedelta(self._kipferl_ordinal - other._kipferl_ordinal)
        return _refuse("-", self, other)

    def __rsub__(self, other):
        return _refuse("-", other, self)

    def __reduce__(self):
        year = self._kipferl_year
        return type(self), (bytes((year >> 8, year & 255, self._kipferl_month, self._kipferl_day)),)


date.min = date(1, 1, 1)
date.max = date(9999, 12, 31)
date.resolution = timedelta(days=1)


class tzinfo:
    """Abstract base class for time zone info objects."""

    def tzname(self, dt):
        """datetime -> string name of time zone."""
        raise NotImplementedError("a tzinfo subclass must implement tzname()")

    def utcoffset(self, dt):
        """datetime -> timedelta showing offset from UTC, negative values indicating West of UTC"""
        raise NotImplementedError("a tzinfo subclass must implement utcoffset()")

    def dst(self, dt):
        """datetime -> DST offset as timedelta positive east of UTC."""
        raise NotImplementedError("a tzinfo subclass must implement dst()")

    def fromutc(self, dt):
        """datetime in UTC -> datetime in local time."""
        if not isinstance(dt, datetime):
            raise TypeError("fromutc: argument must be a datetime")
        if dt.tzinfo is not self:
            raise ValueError("fromutc: dt.tzinfo is not self")
        offset = dt.utcoffset()
        if offset is None:
            raise ValueError("fromutc: non-None utcoffset() result required")
        saving = dt.dst()
        if saving is None:
            raise ValueError("fromutc: non-None dst() result required")
        delta = offset - saving
        if delta:
            dt += delta
            saving = dt.dst()
            if saving is None:
                raise ValueError("fromutc: tz.dst() gave inconsistent results; "
                                 "cannot convert")
        return dt + saving

    def __reduce__(self):
        hook = getattr(self, "__getinitargs__", None)
        return type(self), () if hook is None else hook(), self.__getstate__()


class IsoCalendarDate(_StructSequence):
    """The result of date.isocalendar(). It behaves like a named tuple."""
    _title = "datetime.IsoCalendarDate"
    _fields = ("year", "week", "weekday")

    def __init__(self, year, week, weekday):
        _StructSequence.__init__(self, (year, week, weekday))

    def __reduce__(self):
        return tuple, (self._kipferl_native,)


class time:
    """time([hour[, minute[, second[, microsecond[, tzinfo]]]]]) --> a time object"""

    def __new__(cls, hour=0, minute=0, second=0, microsecond=0, tzinfo=None, *, fold=0):
        if type(hour) is not int and not (second or microsecond or tzinfo or fold):
            state = _state("time", hour, 6, 0, 0, 23)
            if state is not None:
                tzinfo = None if type(minute) is int and minute == 0 else minute
                _check_state_tzinfo(tzinfo)
                hour, minute, second = state[0] & 127, state[1], state[2]
                microsecond = state[3] << 16 | state[4] << 8 | state[5]
                fold = state[0] >> 7
        self = object.__new__(cls)
        fields = _native.check_time(hour, minute, second, microsecond, fold)
        _check_tzinfo(tzinfo)
        (self._kipferl_hour, self._kipferl_minute, self._kipferl_second, self._kipferl_microsecond, self._kipferl_fold,
         self._kipferl_micros) = fields
        self._kipferl_tzinfo = tzinfo
        return self

    @property
    def hour(self):
        return self._kipferl_hour

    @property
    def minute(self):
        return self._kipferl_minute

    @property
    def second(self):
        return self._kipferl_second

    @property
    def microsecond(self):
        return self._kipferl_microsecond

    @property
    def tzinfo(self):
        return self._kipferl_tzinfo

    @property
    def fold(self):
        return self._kipferl_fold

    def _kipferl_difference(self, other, for_equality):
        # Microseconds between both, or None if they are never equal.
        if self._kipferl_tzinfo is other._kipferl_tzinfo:
            return self._kipferl_micros - other._kipferl_micros
        mine = self.utcoffset()
        theirs = other.utcoffset()
        if mine == theirs:
            return self._kipferl_micros - other._kipferl_micros
        if mine is None or theirs is None:
            if for_equality:
                return None
            raise TypeError("can't compare offset-naive and offset-aware times")
        return (self._kipferl_micros - _offset_micros(mine)
                - other._kipferl_micros + _offset_micros(theirs))

    def __eq__(self, other):
        if isinstance(other, time):
            return self._kipferl_difference(other, True) == 0
        return NotImplemented

    def __lt__(self, other):
        if isinstance(other, time):
            return self._kipferl_difference(other, False) < 0
        return _refuse_order("<", self, other)

    def __le__(self, other):
        if isinstance(other, time):
            return self._kipferl_difference(other, False) <= 0
        return _refuse_order("<=", self, other)

    def __gt__(self, other):
        if isinstance(other, time):
            return self._kipferl_difference(other, False) > 0
        return _refuse_order(">", self, other)

    def __ge__(self, other):
        if isinstance(other, time):
            return self._kipferl_difference(other, False) >= 0
        return _refuse_order(">=", self, other)

    def __hash__(self):
        offset = self.replace(fold=0).utcoffset() if self._kipferl_fold else self.utcoffset()
        if not offset:
            return hash(self._kipferl_micros)
        return hash(self._kipferl_micros - _offset_micros(offset))

    def __add__(self, other):
        return _refuse("+", self, other)

    def __radd__(self, other):
        return _refuse("+", other, self)

    def __sub__(self, other):
        return _refuse("-", self, other)

    def __rsub__(self, other):
        return _refuse("-", other, self)

    def __repr__(self):
        text = "%s(%d, %d" % (_type_name(self), self._kipferl_hour, self._kipferl_minute)
        if self._kipferl_microsecond:
            text += ", %d, %d" % (self._kipferl_second, self._kipferl_microsecond)
        elif self._kipferl_second:
            text += ", %d" % self._kipferl_second
        if self._kipferl_tzinfo is not None:
            text += ", tzinfo=" + repr(self._kipferl_tzinfo)
        if self._kipferl_fold:
            text += ", fold=1"
        return text + ")"

    def isoformat(self, timespec="auto"):
        """Return string in ISO 8601 format, [HH[:MM[:SS[.mmm[uuu]]]]][+HH:MM]."""
        text = _native.format_time(self._kipferl_hour, self._kipferl_minute, self._kipferl_second,
                                   self._kipferl_microsecond, timespec)
        offset = self.utcoffset()
        if offset is None:
            return text
        return text + _native.format_offset(offset._kipferl_state, ":")

    def __str__(self):
        return self.isoformat()

    @classmethod
    def fromisoformat(cls, time_string):
        """Construct a time from a string in ISO 8601 format."""
        if not isinstance(time_string, str):
            raise TypeError("fromisoformat: argument must be str")
        fields = _native.parse_time(time_string)
        if fields is None:
            raise ValueError("Invalid isoformat string: %r" % (time_string,))
        hour, minute, second, microsecond, offset = fields
        return cls(hour, minute, second, microsecond, _zone_from(offset))

    def strftime(self, format):
        """format -> strftime() style string."""
        if not isinstance(format, str):
            raise TypeError("strftime() argument 1 must be str, not %s"
                            % _type_name(format))
        offset, name = _zone_for_format(self, format)
        return _native.strftime(
            format, (1900, 1, 1),
            (self._kipferl_hour, self._kipferl_minute, self._kipferl_second, self._kipferl_microsecond),
            None if offset is None else offset._kipferl_state,
            name)

    def __format__(self, format):
        if not isinstance(format, str):
            raise TypeError("__format__() argument 1 must be str, not %s"
                            % _type_name(format))
        if format:
            return self.strftime(format)
        return str(self)

    def utcoffset(self):
        """Return self.tzinfo.utcoffset(self)."""
        if self._kipferl_tzinfo is None:
            return None
        return _check_offset("utcoffset", self._kipferl_tzinfo.utcoffset(None))

    def tzname(self):
        """Return self.tzinfo.tzname(self)."""
        if self._kipferl_tzinfo is None:
            return None
        return _check_name(self._kipferl_tzinfo.tzname(None))

    def dst(self):
        """Return self.tzinfo.dst(self)."""
        if self._kipferl_tzinfo is None:
            return None
        return _check_offset("dst", self._kipferl_tzinfo.dst(None))

    def replace(self, hour=..., minute=..., second=..., microsecond=...,
                tzinfo=..., *, fold=...):
        """Return time with new specified fields."""
        return type(self)(self._kipferl_hour if hour is ... else hour,
                          self._kipferl_minute if minute is ... else minute,
                          self._kipferl_second if second is ... else second,
                          self._kipferl_microsecond if microsecond is ... else microsecond,
                          self._kipferl_tzinfo if tzinfo is ... else tzinfo,
                          fold=self._kipferl_fold if fold is ... else fold)

    def __reduce_ex__(self, protocol):
        state = _state_of_time(self)
        if self._kipferl_fold and protocol > 3:
            state = (state[0] | 128,) + state[1:]
        return type(self), _state_arguments(self, bytes(state))

    def __reduce__(self):
        return time.__reduce_ex__(self, 2)


time.min = time(0, 0, 0)
time.max = time(23, 59, 59, 999999)
time.resolution = timedelta(microseconds=1)


class datetime(date):
    """datetime(year, month, day[, hour[, minute[, second[, microsecond[,tzinfo]]]]])"""

    def __new__(cls, year=..., month=..., day=..., hour=0, minute=0, second=0,
                microsecond=0, tzinfo=None, *, fold=0):
        if day is ... and tzinfo is None and not fold:
            state = _state("datetime", year, 10, 2, 1, 12)
            if state is not None:
                tzinfo = None if month is ... else month
                _check_state_tzinfo(tzinfo)
                year, month, day = state[0] * 256 + state[1], state[2] & 127, state[3]
                hour, minute, second = state[4], state[5], state[6]
                microsecond = state[7] << 16 | state[8] << 8 | state[9]
                fold = state[2] >> 7
        self = object.__new__(cls)
        self._kipferl_year, self._kipferl_month, self._kipferl_day, ordinal = _native.check_date(
            year, month, day)
        (self._kipferl_hour, self._kipferl_minute, self._kipferl_second, self._kipferl_microsecond, self._kipferl_fold,
         micros) = _native.check_time(hour, minute, second, microsecond, fold)
        _check_tzinfo(tzinfo)
        self._kipferl_ordinal = ordinal
        self._kipferl_stamp = (ordinal - 1) * _DAY + micros
        self._kipferl_tzinfo = tzinfo
        return self

    @property
    def hour(self):
        return self._kipferl_hour

    @property
    def minute(self):
        return self._kipferl_minute

    @property
    def second(self):
        return self._kipferl_second

    @property
    def microsecond(self):
        return self._kipferl_microsecond

    @property
    def tzinfo(self):
        return self._kipferl_tzinfo

    @property
    def fold(self):
        return self._kipferl_fold

    @classmethod
    def fromtimestamp(cls, timestamp, tz=None):
        """timestamp[, tz] -> tz's local time from POSIX timestamp."""
        _check_tzinfo(tz)
        fields = _native.from_seconds(timestamp, tz is not None)
        if tz is not None:
            return tz.fromutc(cls(*fields[:7], tz))
        return cls(*fields[:7], None, fold=fields[7])

    @classmethod
    def utcfromtimestamp(cls, timestamp):
        """Construct a naive UTC datetime from a POSIX timestamp."""
        import warnings
        warnings.warn("datetime.datetime.utcfromtimestamp() is deprecated and scheduled "
                      "for removal in a future version. Use timezone-aware "
                      "objects to represent datetimes in UTC: "
                      "datetime.datetime.fromtimestamp(timestamp, datetime.UTC).",
                      DeprecationWarning, stacklevel=2)
        return cls(*_native.from_seconds(timestamp, True)[:7])

    @classmethod
    def now(cls, tz=None):
        """Returns new datetime object representing current time local to tz."""
        _check_tzinfo(tz)
        seconds, microseconds = _native.now()
        fields = list(_native.from_seconds(seconds, tz is not None))
        fields[6] = microseconds
        fold = fields.pop()
        if tz is not None:
            return tz.fromutc(cls(*fields, tz))
        return cls(*fields, None, fold=fold)

    @classmethod
    def today(cls):
        """Current date or datetime:  same as self.__class__.fromtimestamp(time.time())."""
        return cls.now()

    @classmethod
    def utcnow(cls):
        """Return a new datetime representing UTC day and time."""
        import warnings
        warnings.warn("datetime.datetime.utcnow() is deprecated and scheduled for "
                      "removal in a future version. Use timezone-aware "
                      "objects to represent datetimes in UTC: "
                      "datetime.datetime.now(datetime.UTC).",
                      DeprecationWarning, stacklevel=2)
        return cls.now(timezone.utc).replace(tzinfo=None)

    @classmethod
    def combine(cls, date, time, tzinfo=...):
        """date, time -> datetime with same date and time fields"""
        if not isinstance(date, _date_class):
            raise TypeError("combine() argument 1 must be datetime.date, not %s"
                            % _type_name(date))
        if not isinstance(time, _time_class):
            raise TypeError("combine() argument 2 must be datetime.time, not %s"
                            % _type_name(time))
        return cls(date._kipferl_year, date._kipferl_month, date._kipferl_day, time._kipferl_hour,
                   time._kipferl_minute, time._kipferl_second, time._kipferl_microsecond,
                   time._kipferl_tzinfo if tzinfo is ... else tzinfo, fold=time._kipferl_fold)

    @classmethod
    def fromisoformat(cls, date_string):
        """Construct a datetime from a string in ISO 8601 format."""
        if not isinstance(date_string, str):
            raise TypeError("fromisoformat: argument must be str")
        fields = _native.parse_datetime(date_string)
        if fields is None:
            raise ValueError("Invalid isoformat string: %r" % (date_string,))
        return cls(*fields[:7], _zone_from(fields[7]))

    @classmethod
    def strptime(cls, date_string, format):
        """string, format -> new datetime parsed from a string (like time.strptime())."""
        if not isinstance(date_string, str):
            raise TypeError("strptime() argument 1 must be str, not %s"
                            % _type_name(date_string))
        if not isinstance(format, str):
            raise TypeError("strptime() argument 2 must be str, not %s"
                            % _type_name(format))
        fields = _native.strptime(date_string, format)
        zone = None
        if fields[7] is not None:
            offset = timedelta(0, 0, fields[7])
            zone = timezone(offset) if fields[8] is None else timezone(offset, fields[8])
        return cls(*fields[:7], zone)

    def timetuple(self):
        """Return time tuple, compatible with time.localtime()."""
        dst = self.dst()
        return self._kipferl_struct_time((self._kipferl_hour, self._kipferl_minute, self._kipferl_second),
                                 -1 if dst is None else int(bool(dst)))

    def utctimetuple(self):
        """Return UTC time tuple, compatible with time.localtime()."""
        offset = self.utcoffset()
        value = self - offset if offset else self
        return value._kipferl_struct_time((value._kipferl_hour, value._kipferl_minute, value._kipferl_second), 0)

    def _kipferl_local_period(self):
        if self._kipferl_stamp < _DAY:
            raise ValueError("year 0 is out of range")
        return _native.at_local(None, self._kipferl_stamp, self._kipferl_fold)

    def timestamp(self):
        """Return POSIX timestamp as float."""
        if self._kipferl_tzinfo is None:
            seconds = (self._kipferl_stamp - _EPOCH_STAMP) // 1000000 - self._kipferl_local_period()[0]
            return seconds + self._kipferl_microsecond / 1e6
        offset = self.utcoffset()
        micros = self._kipferl_stamp - _EPOCH_STAMP
        if offset is not None:
            micros -= _offset_micros(offset)
        return _native.ratio((0, 0, micros), 1000000)

    def date(self):
        """Return date object with same year, month and day."""
        return date(self._kipferl_year, self._kipferl_month, self._kipferl_day)

    def time(self):
        """Return time object with same time but with tzinfo=None."""
        return time(self._kipferl_hour, self._kipferl_minute, self._kipferl_second, self._kipferl_microsecond,
                    fold=self._kipferl_fold)

    def timetz(self):
        """Return time object with same time and tzinfo."""
        return time(self._kipferl_hour, self._kipferl_minute, self._kipferl_second, self._kipferl_microsecond,
                    self._kipferl_tzinfo, fold=self._kipferl_fold)

    def replace(self, year=..., month=..., day=..., hour=..., minute=...,
                second=..., microsecond=..., tzinfo=..., *, fold=...):
        """Return datetime with new specified fields."""
        return type(self)(self._kipferl_year if year is ... else year,
                          self._kipferl_month if month is ... else month,
                          self._kipferl_day if day is ... else day,
                          self._kipferl_hour if hour is ... else hour,
                          self._kipferl_minute if minute is ... else minute,
                          self._kipferl_second if second is ... else second,
                          self._kipferl_microsecond if microsecond is ... else microsecond,
                          self._kipferl_tzinfo if tzinfo is ... else tzinfo,
                          fold=self._kipferl_fold if fold is ... else fold)

    def _kipferl_local_timezone(self):
        # The period at this moment, which a naive value names in local time.
        if self._kipferl_tzinfo is None:
            offset, _, name = self._kipferl_local_period()
        else:
            utc = self._kipferl_stamp - _offset_micros(self.utcoffset())
            offset, _, name, _ = _native.at_utc(None, utc)
        return timezone(timedelta(seconds=offset), name)

    def astimezone(self, tz=None):
        """tz -> convert to local time in new timezone tz"""
        if tz is not None and not isinstance(tz, tzinfo):
            raise TypeError("tzinfo argument must be None or of a tzinfo subclass, "
                            "not type '%s'" % _type_name(tz))
        source = self
        zone = self._kipferl_tzinfo
        if zone is None:
            zone = self._kipferl_local_timezone()
        elif zone is tz:
            return self
        offset = zone.utcoffset(self)
        if offset is None:
            source = self.replace(tzinfo=None)
            zone = source._kipferl_local_timezone()
            offset = zone.utcoffset(self)
        if tz is None:
            tz = source.replace(tzinfo=zone)._kipferl_local_timezone()
        if zone is tz:
            return self
        return tz.fromutc((source - offset).replace(tzinfo=tz))

    def ctime(self):
        """Return ctime() style string."""
        return "%s %s %2d %02d:%02d:%02d %04d" % (
            _DAYNAMES[self.weekday()], _MONTHNAMES[self._kipferl_month], self._kipferl_day,
            self._kipferl_hour, self._kipferl_minute, self._kipferl_second, self._kipferl_year)

    def isoformat(self, sep="T", timespec="auto"):
        """[sep] -> string in ISO 8601 format, YYYY-MM-DDT[HH[:MM[:SS[.mmm[uuu]]]]][+HH:MM]."""
        if not isinstance(sep, str) or len(sep) != 1:
            raise TypeError("isoformat() argument 1 must be a unicode character, not %s"
                            % _type_name(sep))
        text = (_native.format_date(self._kipferl_year, self._kipferl_month, self._kipferl_day) + sep
                + _native.format_time(self._kipferl_hour, self._kipferl_minute, self._kipferl_second,
                                      self._kipferl_microsecond, timespec))
        offset = self.utcoffset()
        if offset is None:
            return text
        return text + _native.format_offset(offset._kipferl_state, ":")

    def __repr__(self):
        text = "%s(%d, %d, %d, %d, %d" % (
            _type_name(self), self._kipferl_year, self._kipferl_month, self._kipferl_day, self._kipferl_hour,
            self._kipferl_minute)
        if self._kipferl_microsecond:
            text += ", %d, %d" % (self._kipferl_second, self._kipferl_microsecond)
        elif self._kipferl_second:
            text += ", %d" % self._kipferl_second
        if self._kipferl_fold:
            text += ", fold=1"
        if self._kipferl_tzinfo is not None:
            text += ", tzinfo=" + repr(self._kipferl_tzinfo)
        return text + ")"

    def __str__(self):
        return self.isoformat(sep=" ")

    def strftime(self, format):
        """format -> strftime() style string."""
        if not isinstance(format, str):
            raise TypeError("strftime() argument 1 must be str, not %s"
                            % _type_name(format))
        if self._kipferl_tzinfo is not None:
            self.timetuple()  # CPython starts from this tuple, so dst() runs for every format.
        offset, name = _zone_for_format(self, format)
        return _native.strftime(
            format, (self._kipferl_year, self._kipferl_month, self._kipferl_day),
            (self._kipferl_hour, self._kipferl_minute, self._kipferl_second, self._kipferl_microsecond),
            None if offset is None else offset._kipferl_state,
            name)

    def utcoffset(self):
        """Return self.tzinfo.utcoffset(self)."""
        if self._kipferl_tzinfo is None:
            return None
        return _check_offset("utcoffset", self._kipferl_tzinfo.utcoffset(self))

    def tzname(self):
        """Return self.tzinfo.tzname(self)."""
        if self._kipferl_tzinfo is None:
            return None
        return _check_name(self._kipferl_tzinfo.tzname(self))

    def dst(self):
        """Return self.tzinfo.dst(self)."""
        if self._kipferl_tzinfo is None:
            return None
        return _check_offset("dst", self._kipferl_tzinfo.dst(self))

    def _kipferl_depends_on_fold(self):
        return self.utcoffset() != self.replace(fold=1 - self._kipferl_fold).utcoffset()

    def _kipferl_difference(self, other, for_equality):
        # Microseconds between both, or None if they are never equal.
        if self._kipferl_tzinfo is other._kipferl_tzinfo:
            return self._kipferl_stamp - other._kipferl_stamp
        mine = self.utcoffset()
        theirs = other.utcoffset()
        if for_equality and (self._kipferl_depends_on_fold() or other._kipferl_depends_on_fold()):
            return None
        if mine == theirs:
            return self._kipferl_stamp - other._kipferl_stamp
        if mine is None or theirs is None:
            if for_equality:
                return None
            raise TypeError("can't compare offset-naive and offset-aware datetimes")
        return (self._kipferl_stamp - _offset_micros(mine)
                - other._kipferl_stamp + _offset_micros(theirs))

    def __eq__(self, other):
        if isinstance(other, datetime):
            return self._kipferl_difference(other, True) == 0
        if isinstance(other, date):
            return False
        return NotImplemented

    def _kipferl_order(self, operator, other):
        if isinstance(other, datetime):
            return self._kipferl_difference(other, False)
        if isinstance(other, date):
            raise TypeError("can't compare datetime.datetime to datetime.date")
        return _refuse_order(operator, self, other)

    def __lt__(self, other):
        order = self._kipferl_order("<", other)
        return order if order is NotImplemented else order < 0

    def __le__(self, other):
        order = self._kipferl_order("<=", other)
        return order if order is NotImplemented else order <= 0

    def __gt__(self, other):
        order = self._kipferl_order(">", other)
        return order if order is NotImplemented else order > 0

    def __ge__(self, other):
        order = self._kipferl_order(">=", other)
        return order if order is NotImplemented else order >= 0

    def __add__(self, other):
        if isinstance(other, timedelta):
            return type(self)(*_native.shift(self._kipferl_stamp, other._kipferl_state), self._kipferl_tzinfo)
        return _refuse("+", self, other)

    def __radd__(self, other):
        if isinstance(other, timedelta):
            return self + other
        return _refuse("+", other, self)

    def __sub__(self, other):
        if isinstance(other, datetime):
            micros = self._kipferl_stamp - other._kipferl_stamp
            if self._kipferl_tzinfo is not other._kipferl_tzinfo:
                mine = self.utcoffset()
                theirs = other.utcoffset()
                if (mine is None) != (theirs is None):
                    raise TypeError("can't subtract offset-naive and offset-aware datetimes")
                if mine is not None:
                    micros += _offset_micros(theirs) - _offset_micros(mine)
            return timedelta(0, 0, micros)
        if isinstance(other, timedelta):
            return self + timedelta(-other._kipferl_days, -other._kipferl_seconds, -other._kipferl_microseconds)
        return _refuse("-", self, other)

    def __hash__(self):
        offset = self.replace(fold=0).utcoffset() if self._kipferl_fold else self.utcoffset()
        if offset is None:
            return hash(self._kipferl_stamp)
        return hash(self._kipferl_stamp - _offset_micros(offset))

    def __reduce_ex__(self, protocol):
        year, month = self._kipferl_year, self._kipferl_month
        if self._kipferl_fold and protocol > 3:
            month |= 128
        state = (year >> 8, year & 255, month, self._kipferl_day) + _state_of_time(self)
        return type(self), _state_arguments(self, bytes(state))

    def __reduce__(self):
        return datetime.__reduce_ex__(self, 2)


_date_class = date
_time_class = time

datetime.min = datetime(1, 1, 1)
datetime.max = datetime(9999, 12, 31, 23, 59, 59, 999999)
datetime.resolution = timedelta(microseconds=1)


class timezone(tzinfo):
    """Fixed offset from UTC implementation of tzinfo."""

    def __new__(cls, offset=..., name=...):
        if offset is ...:
            raise TypeError("timezone() missing required argument 'offset' (pos 1)")
        if not isinstance(offset, timedelta):
            raise TypeError("timezone() argument 1 must be datetime.timedelta, not %s"
                            % _type_name(offset))
        if name is ...:
            if not offset and hasattr(cls, "utc"):
                return cls.utc
            name = None
        elif not isinstance(name, str):
            raise TypeError("timezone() argument 2 must be str, not %s"
                            % _type_name(name))
        _check_offset("utcoffset", offset, True)
        self = object.__new__(cls)
        self._kipferl_offset = offset
        self._kipferl_name = name
        return self

    def __eq__(self, other):
        if isinstance(other, timezone):
            return self._kipferl_offset == other._kipferl_offset
        return NotImplemented

    def __hash__(self):
        return hash(self._kipferl_offset)

    def __repr__(self):
        if self is timezone.utc:
            return "datetime.timezone.utc"
        if self._kipferl_name is None:
            return "%s(%r)" % (_type_name(self), self._kipferl_offset)
        return "%s(%r, %r)" % (_type_name(self), self._kipferl_offset, self._kipferl_name)

    def __str__(self):
        return self.tzname(None)

    def _kipferl_check(self, method, dt):
        if dt is not None and not isinstance(dt, datetime):
            raise TypeError("%s(dt) argument must be a datetime instance or None, not %s"
                            % (method, _type_name(dt)))

    def utcoffset(self, dt):
        """Return fixed offset."""
        self._kipferl_check("utcoffset", dt)
        return self._kipferl_offset

    def tzname(self, dt):
        """If name is specified when timezone is created, returns the name.
        Otherwise returns offset as 'UTC(+|-)HH:MM'."""
        self._kipferl_check("tzname", dt)
        if self._kipferl_name is not None:
            return self._kipferl_name
        if not self._kipferl_offset:
            return "UTC"
        return "UTC" + _native.format_offset(self._kipferl_offset._kipferl_state, ":")

    def dst(self, dt):
        """Return None."""
        self._kipferl_check("dst", dt)
        return None

    def fromutc(self, dt):
        """datetime in UTC -> datetime in local time."""
        if not isinstance(dt, datetime):
            raise TypeError("fromutc: argument must be a datetime")
        if dt.tzinfo is not self:
            raise ValueError("fromutc: dt.tzinfo is not self")
        return dt + self._kipferl_offset

    def __getinitargs__(self):
        if self._kipferl_name is None:
            return (self._kipferl_offset,)
        return self._kipferl_offset, self._kipferl_name

    def __reduce__(self):
        return type(self), self.__getinitargs__(), None


timezone.utc = timezone(timedelta(0))
timezone.min = timezone(-timedelta(hours=23, minutes=59))
timezone.max = timezone(timedelta(hours=23, minutes=59))
UTC = timezone.utc
