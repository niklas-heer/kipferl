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
    return (value._hour, value._minute, value._second, value._microsecond >> 16,
            value._microsecond >> 8 & 255, value._microsecond & 255)


def _state_arguments(value, state):
    return (state,) if value._tzinfo is None else (state, value._tzinfo)


def _check_state_tzinfo(tz):
    if tz is not None and not isinstance(tz, tzinfo):
        raise TypeError("bad tzinfo state arg")


def _check_tzinfo(tz):
    if tz is not None and not isinstance(tz, tzinfo):
        raise TypeError("tzinfo argument must be None or of a tzinfo subclass, "
                        "not type '%s'" % _type_name(tz))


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
    if not -1 <= offset._days <= 0 or offset._state == (-1, 0, 0):
        raise ValueError("offset must be a timedelta strictly between "
                         "-timedelta(hours=24) and timedelta(hours=24)%s."
                         % (", not %r" % (offset,) if constructor else ""))
    return offset


def _offset_micros(offset):
    return (offset._days * 86400 + offset._seconds) * 1000000 + offset._microseconds


def _zone_from(offset):
    # The offset of an ISO string: whole seconds and microseconds.
    if offset is None:
        return None
    if offset[0] == 0:
        return timezone.utc
    return timezone(timedelta(0, offset[0], offset[1]))


def _delta(state):
    self = object.__new__(timedelta)
    self._days, self._seconds, self._microseconds = state
    self._state = state
    return self


class timedelta:
    """Difference between two datetime values."""

    def __new__(cls, days=0, seconds=0, microseconds=0,
                milliseconds=0, minutes=0, hours=0, weeks=0):
        self = object.__new__(cls)
        state = _native.total((microseconds, milliseconds, seconds, minutes,
                               hours, days, weeks))
        self._days, self._seconds, self._microseconds = state
        self._state = state
        return self

    def __repr__(self):
        parts = []
        if self._days:
            parts.append("days=%d" % self._days)
        if self._seconds:
            parts.append("seconds=%d" % self._seconds)
        if self._microseconds:
            parts.append("microseconds=%d" % self._microseconds)
        return "%s(%s)" % (_type_name(self), ", ".join(parts) or "0")

    def __str__(self):
        minutes, seconds = divmod(self._seconds, 60)
        hours, minutes = divmod(minutes, 60)
        text = "%d:%02d:%02d" % (hours, minutes, seconds)
        if self._days:
            plural = "" if abs(self._days) == 1 else "s"
            text = "%d day%s, %s" % (self._days, plural, text)
        if self._microseconds:
            text += ".%06d" % self._microseconds
        return text

    def total_seconds(self):
        """Total seconds in the duration."""
        return _native.ratio(self._state, 1000000)

    @property
    def days(self):
        """days"""
        return self._days

    @property
    def seconds(self):
        """seconds"""
        return self._seconds

    @property
    def microseconds(self):
        """microseconds"""
        return self._microseconds

    def __add__(self, other):
        if isinstance(other, timedelta):
            return timedelta(self._days + other._days,
                             self._seconds + other._seconds,
                             self._microseconds + other._microseconds)
        if isinstance(other, date):
            return NotImplemented
        return _refuse("+", self, other)

    def __radd__(self, other):
        return _refuse("+", other, self)

    def __sub__(self, other):
        if isinstance(other, timedelta):
            return timedelta(self._days - other._days,
                             self._seconds - other._seconds,
                             self._microseconds - other._microseconds)
        return _refuse("-", self, other)

    def __rsub__(self, other):
        return _refuse("-", other, self)

    def __neg__(self):
        return timedelta(-self._days, -self._seconds, -self._microseconds)

    def __pos__(self):
        return _delta(self._state)

    def __abs__(self):
        return -self if self._days < 0 else _delta(self._state)

    def __mul__(self, other):
        if isinstance(other, (int, float, bool)):
            return _delta(_native.multiply(self._state, other))
        return _refuse("*", self, other)

    def __rmul__(self, other):
        if isinstance(other, (int, float, bool)):
            return _delta(_native.multiply(self._state, other))
        return _refuse("*", other, self)

    def __floordiv__(self, other):
        if isinstance(other, timedelta):
            return _native.floor(self._state, other._state)[0]
        if isinstance(other, (int, bool)):
            return _delta(_native.floor(self._state, other))
        return _refuse("//", self, other)

    def __truediv__(self, other):
        if isinstance(other, timedelta):
            return _native.ratio(self._state, other._state)
        if isinstance(other, (int, float, bool)):
            return _delta(_native.divide(self._state, other))
        return _refuse("/", self, other)

    def __mod__(self, other):
        if isinstance(other, timedelta):
            if not other:
                raise ZeroDivisionError("integer modulo by zero")
            return _delta(_native.floor(self._state, other._state)[1])
        return _refuse("%", self, other)

    def __divmod__(self, other):
        if isinstance(other, timedelta):
            quotient, rest = _native.floor(self._state, other._state)
            return quotient, _delta(rest)
        return _refuse("divmod()", self, other)

    def __eq__(self, other):
        if isinstance(other, timedelta):
            return self._state == other._state
        return NotImplemented

    def __lt__(self, other):
        if isinstance(other, timedelta):
            return self._state < other._state
        return _refuse_order("<", self, other)

    def __le__(self, other):
        if isinstance(other, timedelta):
            return not other._state < self._state
        return _refuse_order("<=", self, other)

    def __gt__(self, other):
        if isinstance(other, timedelta):
            return other._state < self._state
        return _refuse_order(">", self, other)

    def __ge__(self, other):
        if isinstance(other, timedelta):
            return not self._state < other._state
        return _refuse_order(">=", self, other)

    def __hash__(self):
        return hash(self._state)

    def __bool__(self):
        return self._state != (0, 0, 0)

    def __reduce__(self):
        return (type(self), self._state)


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
        self._year, self._month, self._day, self._ordinal = _native.check_date(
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
        return "%s(%d, %d, %d)" % (_type_name(self), self._year, self._month,
                                   self._day)

    def ctime(self):
        """Return ctime() style string."""
        return "%s %s %2d 00:00:00 %04d" % (
            _DAYNAMES[self.weekday()], _MONTHNAMES[self._month], self._day,
            self._year)

    def strftime(self, format):
        """format -> strftime() style string."""
        if not isinstance(format, str):
            raise TypeError("strftime() argument 1 must be str, not %s"
                            % _type_name(format))
        return _native.strftime(format, (self._year, self._month, self._day),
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
        return _native.format_date(self._year, self._month, self._day)

    def __str__(self):
        return self.isoformat()

    @property
    def year(self):
        return self._year

    @property
    def month(self):
        return self._month

    @property
    def day(self):
        return self._day

    def timetuple(self):
        """Return time tuple, compatible with time.localtime()."""
        return self._struct_time((0, 0, 0), -1)

    def _struct_time(self, clock, dst):
        return _time.struct_time((
            self._year, self._month, self._day, clock[0], clock[1], clock[2],
            date.weekday(self), _native.day_of_year(self._year, self._month, self._day), dst))

    def toordinal(self):
        """Return proleptic Gregorian ordinal.  January 1 of year 1 is day 1."""
        return self._ordinal

    def replace(self, year=..., month=..., day=...):
        """Return date with new specified fields."""
        return type(self)(self._year if year is ... else year,
                          self._month if month is ... else month,
                          self._day if day is ... else day)

    def weekday(self):
        """Return the day of the week represented by the date.
        Monday == 0 ... Sunday == 6"""
        return (self._ordinal + 6) % 7

    def isoweekday(self):
        """Return the day of the week represented by the date.
        Monday == 1 ... Sunday == 7"""
        return self._ordinal % 7 or 7

    def isocalendar(self):
        """Return a named tuple containing ISO year, week number, and weekday."""
        return IsoCalendarDate(*_native.iso_week(self._year, self._ordinal))

    def __eq__(self, other):
        if isinstance(other, datetime):
            return NotImplemented
        if isinstance(other, date):
            return self._ordinal == other._ordinal
        return NotImplemented

    def _other_ordinal(self, operator, other):
        if isinstance(other, datetime):
            raise TypeError("can't compare datetime.datetime to datetime.date")
        if isinstance(other, date):
            return other._ordinal
        return _refuse_order(operator, self, other)

    def __lt__(self, other):
        ordinal = self._other_ordinal("<", other)
        return ordinal if ordinal is NotImplemented else self._ordinal < ordinal

    def __le__(self, other):
        ordinal = self._other_ordinal("<=", other)
        return ordinal if ordinal is NotImplemented else self._ordinal <= ordinal

    def __gt__(self, other):
        ordinal = self._other_ordinal(">", other)
        return ordinal if ordinal is NotImplemented else self._ordinal > ordinal

    def __ge__(self, other):
        ordinal = self._other_ordinal(">=", other)
        return ordinal if ordinal is NotImplemented else self._ordinal >= ordinal

    def __hash__(self):
        return hash(self._ordinal)

    def _add_days(self, days):
        ordinal = self._ordinal + days
        if not 0 < ordinal <= 3652059:
            raise OverflowError("date value out of range")
        return type(self)(*_native.civil(ordinal))

    def __add__(self, other):
        if isinstance(other, timedelta):
            return self._add_days(other._days)
        return _refuse("+", self, other)

    def __radd__(self, other):
        if isinstance(other, timedelta):
            return self + other
        return _refuse("+", other, self)

    def __sub__(self, other):
        if isinstance(other, timedelta):
            return self._add_days(-other._days)
        if isinstance(other, date) and not isinstance(other, datetime):
            return timedelta(self._ordinal - other._ordinal)
        return _refuse("-", self, other)

    def __rsub__(self, other):
        return _refuse("-", other, self)

    def __reduce__(self):
        year = self._year
        return type(self), (bytes((year >> 8, year & 255, self._month, self._day)),)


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
        (self._hour, self._minute, self._second, self._microsecond, self._fold,
         self._micros) = fields
        self._tzinfo = tzinfo
        return self

    @property
    def hour(self):
        return self._hour

    @property
    def minute(self):
        return self._minute

    @property
    def second(self):
        return self._second

    @property
    def microsecond(self):
        return self._microsecond

    @property
    def tzinfo(self):
        return self._tzinfo

    @property
    def fold(self):
        return self._fold

    def _difference(self, other, for_equality):
        # Microseconds between both, or None if they are never equal.
        if self._tzinfo is other._tzinfo:
            return self._micros - other._micros
        mine = self.utcoffset()
        theirs = other.utcoffset()
        if mine == theirs:
            return self._micros - other._micros
        if mine is None or theirs is None:
            if for_equality:
                return None
            raise TypeError("can't compare offset-naive and offset-aware times")
        return (self._micros - _offset_micros(mine)
                - other._micros + _offset_micros(theirs))

    def __eq__(self, other):
        if isinstance(other, time):
            return self._difference(other, True) == 0
        return NotImplemented

    def __lt__(self, other):
        if isinstance(other, time):
            return self._difference(other, False) < 0
        return _refuse_order("<", self, other)

    def __le__(self, other):
        if isinstance(other, time):
            return self._difference(other, False) <= 0
        return _refuse_order("<=", self, other)

    def __gt__(self, other):
        if isinstance(other, time):
            return self._difference(other, False) > 0
        return _refuse_order(">", self, other)

    def __ge__(self, other):
        if isinstance(other, time):
            return self._difference(other, False) >= 0
        return _refuse_order(">=", self, other)

    def __hash__(self):
        offset = self.replace(fold=0).utcoffset() if self._fold else self.utcoffset()
        if not offset:
            return hash(self._micros)
        return hash(self._micros - _offset_micros(offset))

    def __add__(self, other):
        return _refuse("+", self, other)

    def __radd__(self, other):
        return _refuse("+", other, self)

    def __sub__(self, other):
        return _refuse("-", self, other)

    def __rsub__(self, other):
        return _refuse("-", other, self)

    def __repr__(self):
        text = "%s(%d, %d" % (_type_name(self), self._hour, self._minute)
        if self._microsecond:
            text += ", %d, %d" % (self._second, self._microsecond)
        elif self._second:
            text += ", %d" % self._second
        if self._tzinfo is not None:
            text += ", tzinfo=" + repr(self._tzinfo)
        if self._fold:
            text += ", fold=1"
        return text + ")"

    def isoformat(self, timespec="auto"):
        """Return string in ISO 8601 format, [HH[:MM[:SS[.mmm[uuu]]]]][+HH:MM]."""
        text = _native.format_time(self._hour, self._minute, self._second,
                                   self._microsecond, timespec)
        offset = self.utcoffset()
        if offset is None:
            return text
        return text + _native.format_offset(offset._state, ":")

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
        offset = self.utcoffset() if "z" in format else None
        return _native.strftime(
            format, (1900, 1, 1),
            (self._hour, self._minute, self._second, self._microsecond),
            None if offset is None else offset._state,
            self.tzname() if "%Z" in format else None)

    def __format__(self, format):
        if not isinstance(format, str):
            raise TypeError("__format__() argument 1 must be str, not %s"
                            % _type_name(format))
        if format:
            return self.strftime(format)
        return str(self)

    def utcoffset(self):
        """Return self.tzinfo.utcoffset(self)."""
        if self._tzinfo is None:
            return None
        return _check_offset("utcoffset", self._tzinfo.utcoffset(None))

    def tzname(self):
        """Return self.tzinfo.tzname(self)."""
        if self._tzinfo is None:
            return None
        return _check_name(self._tzinfo.tzname(None))

    def dst(self):
        """Return self.tzinfo.dst(self)."""
        if self._tzinfo is None:
            return None
        return _check_offset("dst", self._tzinfo.dst(None))

    def replace(self, hour=..., minute=..., second=..., microsecond=...,
                tzinfo=..., *, fold=...):
        """Return time with new specified fields."""
        return type(self)(self._hour if hour is ... else hour,
                          self._minute if minute is ... else minute,
                          self._second if second is ... else second,
                          self._microsecond if microsecond is ... else microsecond,
                          self._tzinfo if tzinfo is ... else tzinfo,
                          fold=self._fold if fold is ... else fold)

    def __reduce_ex__(self, protocol):
        state = _state_of_time(self)
        if self._fold and protocol > 3:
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
        self._year, self._month, self._day, ordinal = _native.check_date(
            year, month, day)
        (self._hour, self._minute, self._second, self._microsecond, self._fold,
         micros) = _native.check_time(hour, minute, second, microsecond, fold)
        _check_tzinfo(tzinfo)
        self._ordinal = ordinal
        self._stamp = (ordinal - 1) * _DAY + micros
        self._tzinfo = tzinfo
        return self

    @property
    def hour(self):
        return self._hour

    @property
    def minute(self):
        return self._minute

    @property
    def second(self):
        return self._second

    @property
    def microsecond(self):
        return self._microsecond

    @property
    def tzinfo(self):
        return self._tzinfo

    @property
    def fold(self):
        return self._fold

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
        return cls(date._year, date._month, date._day, time._hour,
                   time._minute, time._second, time._microsecond,
                   time._tzinfo if tzinfo is ... else tzinfo, fold=time._fold)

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
        return self._struct_time((self._hour, self._minute, self._second),
                                 -1 if dst is None else int(bool(dst)))

    def utctimetuple(self):
        """Return UTC time tuple, compatible with time.localtime()."""
        offset = self.utcoffset()
        value = self - offset if offset else self
        return value._struct_time((value._hour, value._minute, value._second), 0)

    def _local_period(self):
        if self._stamp < _DAY:
            raise ValueError("year 0 is out of range")
        return _native.at_local(None, self._stamp, self._fold)

    def timestamp(self):
        """Return POSIX timestamp as float."""
        if self._tzinfo is None:
            seconds = (self._stamp - _EPOCH_STAMP) // 1000000 - self._local_period()[0]
            return seconds + self._microsecond / 1e6
        offset = self.utcoffset()
        micros = self._stamp - _EPOCH_STAMP
        if offset is not None:
            micros -= _offset_micros(offset)
        return _native.ratio((0, 0, micros), 1000000)

    def date(self):
        """Return date object with same year, month and day."""
        return date(self._year, self._month, self._day)

    def time(self):
        """Return time object with same time but with tzinfo=None."""
        return time(self._hour, self._minute, self._second, self._microsecond,
                    fold=self._fold)

    def timetz(self):
        """Return time object with same time and tzinfo."""
        return time(self._hour, self._minute, self._second, self._microsecond,
                    self._tzinfo, fold=self._fold)

    def replace(self, year=..., month=..., day=..., hour=..., minute=...,
                second=..., microsecond=..., tzinfo=..., *, fold=...):
        """Return datetime with new specified fields."""
        return type(self)(self._year if year is ... else year,
                          self._month if month is ... else month,
                          self._day if day is ... else day,
                          self._hour if hour is ... else hour,
                          self._minute if minute is ... else minute,
                          self._second if second is ... else second,
                          self._microsecond if microsecond is ... else microsecond,
                          self._tzinfo if tzinfo is ... else tzinfo,
                          fold=self._fold if fold is ... else fold)

    def _local_timezone(self):
        # The period at this moment, which a naive value names in local time.
        if self._tzinfo is None:
            offset, _, name = self._local_period()
        else:
            utc = self._stamp - _offset_micros(self.utcoffset())
            offset, _, name, _ = _native.at_utc(None, utc)
        return timezone(timedelta(seconds=offset), name)

    def astimezone(self, tz=None):
        """tz -> convert to local time in new timezone tz"""
        if tz is not None and not isinstance(tz, tzinfo):
            raise TypeError("tzinfo argument must be None or of a tzinfo subclass, "
                            "not type '%s'" % _type_name(tz))
        source = self
        zone = self._tzinfo
        if zone is None:
            zone = self._local_timezone()
        elif zone is tz:
            return self
        offset = zone.utcoffset(self)
        if offset is None:
            source = self.replace(tzinfo=None)
            zone = source._local_timezone()
            offset = zone.utcoffset(self)
        if tz is None:
            tz = source.replace(tzinfo=zone)._local_timezone()
        if zone is tz:
            return self
        return tz.fromutc((source - offset).replace(tzinfo=tz))

    def ctime(self):
        """Return ctime() style string."""
        return "%s %s %2d %02d:%02d:%02d %04d" % (
            _DAYNAMES[self.weekday()], _MONTHNAMES[self._month], self._day,
            self._hour, self._minute, self._second, self._year)

    def isoformat(self, sep="T", timespec="auto"):
        """[sep] -> string in ISO 8601 format, YYYY-MM-DDT[HH[:MM[:SS[.mmm[uuu]]]]][+HH:MM]."""
        if not isinstance(sep, str) or len(sep) != 1:
            raise TypeError("isoformat() argument 1 must be a unicode character, not %s"
                            % _type_name(sep))
        text = (_native.format_date(self._year, self._month, self._day) + sep
                + _native.format_time(self._hour, self._minute, self._second,
                                      self._microsecond, timespec))
        offset = self.utcoffset()
        if offset is None:
            return text
        return text + _native.format_offset(offset._state, ":")

    def __repr__(self):
        text = "%s(%d, %d, %d, %d, %d" % (
            _type_name(self), self._year, self._month, self._day, self._hour,
            self._minute)
        if self._microsecond:
            text += ", %d, %d" % (self._second, self._microsecond)
        elif self._second:
            text += ", %d" % self._second
        if self._fold:
            text += ", fold=1"
        if self._tzinfo is not None:
            text += ", tzinfo=" + repr(self._tzinfo)
        return text + ")"

    def __str__(self):
        return self.isoformat(sep=" ")

    def strftime(self, format):
        """format -> strftime() style string."""
        if not isinstance(format, str):
            raise TypeError("strftime() argument 1 must be str, not %s"
                            % _type_name(format))
        offset = self.utcoffset() if "z" in format else None
        return _native.strftime(
            format, (self._year, self._month, self._day),
            (self._hour, self._minute, self._second, self._microsecond),
            None if offset is None else offset._state,
            self.tzname() if "%Z" in format else None)

    def utcoffset(self):
        """Return self.tzinfo.utcoffset(self)."""
        if self._tzinfo is None:
            return None
        return _check_offset("utcoffset", self._tzinfo.utcoffset(self))

    def tzname(self):
        """Return self.tzinfo.tzname(self)."""
        if self._tzinfo is None:
            return None
        return _check_name(self._tzinfo.tzname(self))

    def dst(self):
        """Return self.tzinfo.dst(self)."""
        if self._tzinfo is None:
            return None
        return _check_offset("dst", self._tzinfo.dst(self))

    def _depends_on_fold(self):
        return self.utcoffset() != self.replace(fold=1 - self._fold).utcoffset()

    def _difference(self, other, for_equality):
        # Microseconds between both, or None if they are never equal.
        if self._tzinfo is other._tzinfo:
            return self._stamp - other._stamp
        mine = self.utcoffset()
        theirs = other.utcoffset()
        if for_equality and (self._depends_on_fold() or other._depends_on_fold()):
            return None
        if mine == theirs:
            return self._stamp - other._stamp
        if mine is None or theirs is None:
            if for_equality:
                return None
            raise TypeError("can't compare offset-naive and offset-aware datetimes")
        return (self._stamp - _offset_micros(mine)
                - other._stamp + _offset_micros(theirs))

    def __eq__(self, other):
        if isinstance(other, datetime):
            return self._difference(other, True) == 0
        if isinstance(other, date):
            return False
        return NotImplemented

    def _order(self, operator, other):
        if isinstance(other, datetime):
            return self._difference(other, False)
        if isinstance(other, date):
            raise TypeError("can't compare datetime.datetime to datetime.date")
        return _refuse_order(operator, self, other)

    def __lt__(self, other):
        order = self._order("<", other)
        return order if order is NotImplemented else order < 0

    def __le__(self, other):
        order = self._order("<=", other)
        return order if order is NotImplemented else order <= 0

    def __gt__(self, other):
        order = self._order(">", other)
        return order if order is NotImplemented else order > 0

    def __ge__(self, other):
        order = self._order(">=", other)
        return order if order is NotImplemented else order >= 0

    def __add__(self, other):
        if isinstance(other, timedelta):
            return type(self)(*_native.shift(self._stamp, other._state), self._tzinfo)
        return _refuse("+", self, other)

    def __radd__(self, other):
        if isinstance(other, timedelta):
            return self + other
        return _refuse("+", other, self)

    def __sub__(self, other):
        if isinstance(other, datetime):
            micros = self._stamp - other._stamp
            if self._tzinfo is not other._tzinfo:
                mine = self.utcoffset()
                theirs = other.utcoffset()
                if (mine is None) != (theirs is None):
                    raise TypeError("can't subtract offset-naive and offset-aware datetimes")
                if mine is not None:
                    micros += _offset_micros(theirs) - _offset_micros(mine)
            return timedelta(0, 0, micros)
        if isinstance(other, timedelta):
            return self + timedelta(-other._days, -other._seconds, -other._microseconds)
        return _refuse("-", self, other)

    def __hash__(self):
        offset = self.replace(fold=0).utcoffset() if self._fold else self.utcoffset()
        if offset is None:
            return hash(self._stamp)
        return hash(self._stamp - _offset_micros(offset))

    def __reduce_ex__(self, protocol):
        year, month = self._year, self._month
        if self._fold and protocol > 3:
            month |= 128
        state = (year >> 8, year & 255, month, self._day) + _state_of_time(self)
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
        self._offset = offset
        self._name = name
        return self

    def __eq__(self, other):
        if isinstance(other, timezone):
            return self._offset == other._offset
        return NotImplemented

    def __hash__(self):
        return hash(self._offset)

    def __repr__(self):
        if self is timezone.utc:
            return "datetime.timezone.utc"
        if self._name is None:
            return "%s(%r)" % (_type_name(self), self._offset)
        return "%s(%r, %r)" % (_type_name(self), self._offset, self._name)

    def __str__(self):
        return self.tzname(None)

    def _check(self, method, dt):
        if dt is not None and not isinstance(dt, datetime):
            raise TypeError("%s(dt) argument must be a datetime instance or None, not %s"
                            % (method, _type_name(dt)))

    def utcoffset(self, dt):
        """Return fixed offset."""
        self._check("utcoffset", dt)
        return self._offset

    def tzname(self, dt):
        """If name is specified when timezone is created, returns the name.
        Otherwise returns offset as 'UTC(+|-)HH:MM'."""
        self._check("tzname", dt)
        if self._name is not None:
            return self._name
        if not self._offset:
            return "UTC"
        return "UTC" + _native.format_offset(self._offset._state, ":")

    def dst(self, dt):
        """Return None."""
        self._check("dst", dt)
        return None

    def fromutc(self, dt):
        """datetime in UTC -> datetime in local time."""
        if not isinstance(dt, datetime):
            raise TypeError("fromutc: argument must be a datetime")
        if dt.tzinfo is not self:
            raise ValueError("fromutc: dt.tzinfo is not self")
        return dt + self._offset

    def __getinitargs__(self):
        if self._name is None:
            return (self._offset,)
        return self._offset, self._name

    def __reduce__(self):
        return type(self), self.__getinitargs__(), None


timezone.utc = timezone(timedelta(0))
timezone.min = timezone(-timedelta(hours=23, minutes=59))
timezone.max = timezone(timedelta(hours=23, minutes=59))
UTC = timezone.utc
