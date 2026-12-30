from _signal import (alarm, default_int_handler, getitimer, pause,
                     raise_signal, setitimer, strsignal, NSIG)
import _signal

ITIMER_REAL = 0
ITIMER_VIRTUAL = 1
ITIMER_PROF = 2


class itimer_error(OSError):
    pass


# CPython has the class under this name only.
ItimerError = itimer_error
del itimer_error
if "SIGIO" in globals() and SIGIO != 23:
    SIGPOLL = SIGIO


def valid_signals():
    return {number for name, number in _signal.names}


def _number(value):
    return value.value if isinstance(value, _Member) else value


# `Signals` looks like the IntEnum of CPython. The engine cannot subclass int,
# so the module constants stay plain integers, and only `Signals` has names.
class _Member:
    def __init__(self, name, value):
        self.name = name
        self.value = value
        self._name_ = name
        self._value_ = value

    def __repr__(self):
        return "<%s.%s: %d>" % (type(self).__name__, self.name, self.value)

    def __str__(self):
        return str(self.value)

    def __format__(self, spec):
        return format(self.value, spec)

    def __reduce_ex__(self, protocol):
        # The name of the class is the one of the enum in CPython.
        return globals()[type(self).__name__], (self.value,)

    def __int__(self):
        return self.value

    def __index__(self):
        return self.value

    def __hash__(self):
        return hash(self.value)

    def __eq__(self, other):
        return self.value == (other.value if isinstance(other, _Member) else other)

    def __ne__(self, other):
        return not self == other

    def __lt__(self, other):
        return self.value < _number(other)

    def __le__(self, other):
        return self.value <= _number(other)

    def __gt__(self, other):
        return self.value > _number(other)

    def __ge__(self, other):
        return self.value >= _number(other)

    def __neg__(self):
        return -self.value

    def __add__(self, other):
        return self.value + other

    def __radd__(self, other):
        return other + self.value


class Signals(_Member):
    pass


class Handlers(_Member):
    def __new__(cls, value, *more):
        # as in every enum, several values stand for one tuple
        value = (value, *more) if more else value
        for member in (SIG_DFL, SIG_IGN):
            if member.value == _number(value):
                return member
        raise ValueError("%r is not a valid Handlers" % (value,))

    def __init__(self, *values):
        pass


def _handler(name, value):
    handler = object.__new__(Handlers)
    _Member.__init__(handler, name, value)
    setattr(Handlers, name, handler)
    return handler


SIG_DFL = _handler("SIG_DFL", 0)
SIG_IGN = _handler("SIG_IGN", 1)


def _shown(handler):
    if isinstance(handler, int):
        return SIG_IGN if handler else SIG_DFL
    return handler


def signal(signalnum, handler):
    """Set the action for the given signal and return the previous one."""
    if isinstance(handler, Handlers):
        handler = handler.value
    return _shown(_signal.signal(signalnum, handler))


def getsignal(signalnum):
    """Return the current action for the given signal."""
    return _shown(_signal.getsignal(signalnum))


_SignalsMember = Signals


class _Signals:
    def __reduce__(self):
        return "Signals"

    def __init__(self):
        self.__members__ = {}
        self._values = {}
        for name, number in _signal.names:
            if number not in self._values:
                self._values[number] = _SignalsMember(name, number)
            member = self._values[number]
            self.__members__[name] = member
            setattr(self, name, member)

    def __call__(self, value):
        value = _number(value)
        if value not in self._values:
            raise ValueError("%d is not a valid Signals" % value)
        return self._values[value]

    def __getitem__(self, name):
        return self.__members__[name]

    def __iter__(self):
        return iter(list(self._values.values()))

    def __len__(self):
        return len(self._values)

    def __contains__(self, value):
        return _number(value) in self._values

    def __repr__(self):
        return "<enum 'Signals'>"


Signals = _Signals()
