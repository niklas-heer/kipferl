# behaviour: pickle.dumps.writes-what-cpython-can-read
# profiles: full
# Every value is read back with stand-ins for all classes and functions. So the
# output shows what the data asks a reader to do, whoever that reader is.
import array
import collections
import dataclasses
import datetime
import difflib
import enum
import functools
import io
import operator
import pathlib
import pickle
import random
import re
import signal
import statistics
import types
import typing
import urllib.parse
import uuid
import zipfile


class Point(typing.NamedTuple):
    x: int
    y: str = "y"


Pair = collections.namedtuple("Pair", "a b")
T = typing.TypeVar("T")


class Color(enum.Enum):
    RED = 1


class Level(enum.IntEnum):
    LOW = 1


class Right(enum.Flag):
    READ = 1
    WRITE = 2


@dataclasses.dataclass
class Data:
    a: int
    b: list


@dataclasses.dataclass(frozen=True, slots=True)
class Frozen:
    a: int


class Slots:
    __slots__ = ("a", "b")


class Table(dict):
    pass


class Failure(Exception):
    pass


def function(x: int = 1) -> str:
    return str(x)


function()
slots = Slots()
slots.a = 1
table = Table(a=1)
table.note = "n"
failure = Failure("x", 1)
failure.note = "n"
zone = datetime.timezone(datetime.timedelta(hours=1), "Z")
default = collections.defaultdict(list, a=[1])
bounded = collections.deque([1, 2], 3)
item = zipfile.ZipInfo("a.txt")
item.comment, item.extra = b"comment", b"extra"
namespace = types.SimpleNamespace(a=1, b=[2])

VALUES = [
    None, True, 0, 255, 65536, -1, 2**40, 1.5, "text", "\u00e9\U0001f600", b"bytes", bytearray(b"ab"), 1 + 2j,
    (), (1,), (1, 2, 3, 4), [], [1, 2], {}, {"a": 1, "b": 2}, {3}, frozenset({3}), range(1, 9, 2), slice(1, None, 2), ..., NotImplemented,
    int, dict, type(None), len, function, Data, Color, ValueError, re.compile, collections.OrderedDict, operator.add,
    [].append, "a".upper, {}.get, int.from_bytes, datetime.datetime.now, Data(1, []).__eq__,
    datetime.date(2024, 2, 29), datetime.time(1, 2, 3, 4, fold=1), datetime.time(1, tzinfo=zone), datetime.timedelta(1, 2, 3), zone,
    datetime.datetime(2024, 2, 29, 1, 2, 3, 4, zone, fold=1), datetime.datetime(2024, 1, 1),
    array.array("i", [1, 2]), array.array("d", [1.5]), array.array("u", "a\u00e9"), collections.deque([1]), bounded,
    collections.OrderedDict(a=1), default, collections.Counter("aab"), collections.ChainMap({"a": 1}), collections.UserDict(a=1),
    collections.UserList([1]), collections.UserString("a"), Pair(1, 2), Point(1), Color.RED, Level.LOW, Right.READ | Right.WRITE,
    Data(1, [2]), Frozen(1), slots, table, failure, ValueError("x", 2), KeyError("k"), OSError(2, "text", "file"), StopIteration(3),
    UnicodeDecodeError("utf-8", b"a", 0, 1, "why"), ImportError("x", name="n"), pickle.PicklingError("x"),
    pathlib.Path("a/b"), pathlib.PurePosixPath("/a"), uuid.UUID(int=5),
    uuid.UUID(int=5, is_safe=uuid.SafeUUID.safe), functools.partial(int, "10", base=2), functools.reduce, re.compile("a+", re.I), re.match,
    namespace, types.SimpleNamespace(), int | str, int | None, typing.Literal["a", 1], typing.Literal["a"],
    typing.Annotated[int, "x"], typing.List, typing.Any, T, random.Random(5), signal.Signals.SIGTERM, signal.SIG_DFL,
    statistics.NormalDist(1, 2), statistics.LinearRegression(1, 2), difflib.Match(1, 2, 3), urllib.parse.urlparse("a://b/c?d#e"),
    item, io.BytesIO(b"abc"), io.StringIO("a\nb"),
]


CONTAINERS = "list tuple set frozenset"


class Node:
    """What a class or function of the data gives."""

    def __new__(cls, *arguments):
        self = object.__new__(cls)
        self.arguments = arguments
        self.after = []
        return self

    def __setstate__(self, state):
        self.after.append(("state", state))

    def extend(self, items):
        self.after.append(("items", *items))

    def __setitem__(self, key, value):
        self.after.append(("item", key, value))


def show(value):
    if isinstance(value, type) and issubclass(value, Node):
        return value.__name__
    if isinstance(value, Node):
        after = "".join([" " + entry[0] + show(entry[1:]) for entry in value.after])
        return type(value).__name__ + show(value.arguments) + after
    if type(value) is dict:
        return "{" + ", ".join([show(key) + ": " + show(item) for key, item in value.items()]) + "}"
    if CONTAINERS.count(type(value).__name__):
        return type(value).__name__ + "[" + ", ".join([show(item) for item in value]) + "]"
    return repr(value)


class Structure(pickle.Unpickler):
    def find_class(self, module, name):
        # A module in C has the name of its Python module with a line in front.
        return type(f"{module.removeprefix('_')}.{name}", (Node,), {})


for value in VALUES:
    for protocol in range(6):
        try:
            data = pickle.dumps(value, protocol)
        except (TypeError, pickle.PicklingError) as error:
            print(protocol, type(error).__name__, error)
        else:
            print(protocol, show(Structure(io.BytesIO(data)).load()))
