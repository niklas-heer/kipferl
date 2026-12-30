# behaviour: pickle.dumps.keeps-attributes-with-any-name
# Kipferl marks some values with attributes that start with an underscore. An object
# of the program can have attributes with the same names, and copies keep them.
import array
import collections
import copy
import datetime
import enum
import pickle
import typing

NAMES = ["_native", "_a", "_items", "_values", "_value", "_generator", "_data"]
NAMES += ["_year", "_month", "_day", "_hour", "_stamp", "_ordinal", "_state", "_tzinfo", "_fold", "_order", "_days"]


class Plain:
    pass


class Bag(set):
    pass


class Line(collections.deque):
    pass


class Table(dict):
    pass


class Numbers(array.array):
    pass


class Day(datetime.date):
    pass


class Moment(datetime.datetime):
    pass


class Clock(datetime.time):
    pass


class Length(datetime.timedelta):
    pass


class Place(typing.NamedTuple):
    x: int


class Failure(Exception):
    pass


class Color(enum.Enum):
    RED = 1


def fill(original):
    for index, name in enumerate(NAMES):
        setattr(original, name, index)
    original._kipferl_native = "native"
    original._kipferl_base = "base"


def names_of(version):
    return [version._kipferl_native, version._kipferl_base] + [getattr(version, name) for name in NAMES]


def show_pickles(title, original, content):
    fill(original)
    for protocol in range(6):
        version = pickle.loads(pickle.dumps(original, protocol))
        print(title, protocol, names_of(version), content(version))


def show_dates(title, original, content):
    # The pickle of a date has no attributes of the subclass.
    fill(original)
    versions = [pickle.loads(pickle.dumps(original, protocol)) for protocol in range(6)]
    print(title, original._year, [content(version) for version in [copy.copy(original), copy.deepcopy(original)] + versions])


def show(title, original, content):
    fill(original)
    for version in [copy.copy(original), copy.deepcopy(original)]:
        print(title, names_of(version), content(version))
    show_pickles(title, original, content)


show("plain", Plain(), lambda value: type(value).__name__)
show("set", Bag([1]), list)
show_pickles("deque", Line([1, 2], 5), lambda value: (list(value), value.maxlen))
show("dict", Table(a=1), lambda value: list(value.items()))
show_pickles("array", Numbers("i", [1, 2]), lambda value: value.tolist())
show_dates("date", Day(2024, 2, 3), lambda value: value.isoformat())
show_dates("datetime", Moment(2024, 2, 3, 4, 5, fold=1), lambda value: (value.isoformat(), value.fold))
show_dates("time", Clock(4, 5, 6), lambda value: value.isoformat())
show_dates("timedelta", Length(4, 5), lambda value: (value.days, value.total_seconds()))
show("exception", Failure("a"), lambda value: value.args)
print(copy.copy(Color.RED) is Color.RED, copy.copy(Place(1)))
