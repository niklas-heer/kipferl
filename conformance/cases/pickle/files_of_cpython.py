# behaviour: pickle.load.reads-files-of-cpython
# profiles: full
# DATA is what CPython 3.12.14 writes for each value with each protocol from 0
# to 5: `gzip.compress(b"".join(pickle.dumps(...)))` as Base64.
import array
import base64
import bisect
import collections
import copy
import dataclasses
import datetime
import difflib
import enum
import functools
import gzip
import hashlib
import heapq
import hmac
import io
import json
import operator
import os
import pathlib
import pickle
import random
import re
import signal
import statistics
import string
import types
import typing
import urllib.parse
import uuid
import warnings
import zipfile
import zoneinfo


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


class Plain:
    pass


class Slots:
    __slots__ = ("a", "b")


class Table(dict):
    pass


class Failure(Exception):
    pass


def function(x: int = 1) -> str:
    return str(x)


function()
plain = Plain()
plain.a = [1]
slots = Slots()
slots.a = 1
table = Table(a=1)
table.note = "n"
failure = Failure("x", 1)
failure.note = "n"
zone = datetime.timezone(datetime.timedelta(hours=1), "Z")
default = collections.defaultdict(list, a=[1])
item = zipfile.ZipInfo("a.txt", (2020, 1, 2, 3, 4, 6))
item.comment = b"c"
generator = random.Random(5)
next_number = random.Random(5).random()


def same(value):
    return value


def with_type(value):
    return type(value).__name__, value


def with_fold(value):
    return repr(value), value.fold


def error(value):
    return type(value).__name__, value.args, str(value), sorted(value.__dict__.items())



# What to compare, the first protocol, and the values that are compared in this way.
# Before protocol 2, CPython refuses objects with slots.
GROUPS = [
    (same, 0, [
        None, True, 0, 255, 65536, -1, 2**40, -2**62, 1.5, "text", "\u00e9\U0001f600", b"bytes", 1 + 2j, ..., NotImplemented,
        int, dict, type(None), len, function, Data, Color, ValueError, json.dumps, collections.OrderedDict, dict.get, str.join,
        T, os.fspath, os.scandir, os.WEXITSTATUS, os.path.join, os.path.normpath, operator.add, functools.reduce, functools.cmp_to_key,
        heapq.heappush, bisect.insort, warnings.warn, hashlib.sha256, hashlib.md5, hmac.compare_digest, re.match, re.compile, copy.copy,
        pickle.PicklingError, io.open, signal.signal, zoneinfo.ZoneInfoNotFoundError, random.Random,
        typing.Any, Color.RED, Right.READ | Right.WRITE,
    ]),
    (with_type, 0, [
        bytearray(b"ab"), (), (1,), (1, 2, 3, 4), [], [1, 2], {}, {"a": 1, "b": 2}, {3, 4}, frozenset({3}), range(1, 9, 2),
        slice(1, None, 2), Level.LOW, Data(1, [2]), Frozen(1), collections.deque([1]), collections.OrderedDict(b=1, a=2),
        collections.Counter("aab"), collections.ChainMap({"a": 1}), collections.UserDict(a=1), collections.UserList([1]),
        collections.UserString("a"), Pair(1, 2), datetime.date(2024, 2, 29), datetime.timedelta(1, 2, 3), zone, datetime.timezone.utc,
        array.array("i", [1, 2]), array.array("d", [1.5]), array.array("u", "a\u00e9"), array.array("Q", [2**40]), array.array("b"),
        pathlib.Path("a/b"), pathlib.PurePosixPath("/a"), uuid.UUID("12345678-1234-5678-1234-567812345678"), uuid.UUID(int=5),
        uuid.UUID("ffffffff-ffff-ffff-ffff-ffffffffffff"), types.SimpleNamespace(a=1, b=[2]), types.SimpleNamespace(),
        int | str, int | None, statistics.NormalDist(1, 2), statistics.LinearRegression(1, 2), difflib.Match(1, 2, 3),
        urllib.parse.urlparse("a://b/c?d#e"),
        string.Template("$a").template, re.compile("a+", re.I), zoneinfo.ZoneInfo("UTC"),
    ]),
    (with_fold, 0, [
        datetime.time(1, 2, 3, 4), datetime.time(1, 2, 3, 4, fold=1), datetime.time(1, tzinfo=zone, fold=1), datetime.datetime(2024, 1, 1),
        datetime.datetime(2024, 2, 29, 1, 2, 3, 4, zone, fold=1), datetime.datetime.max,
    ]),
    (error, 0, [
        failure, ValueError("x", 2), KeyError("k"), OSError(2, "text", "file"), FileNotFoundError(2, "text"), StopIteration(3),
        UnicodeDecodeError("utf-8", b"a", 0, 1, "why"), pickle.UnpicklingError("x"), zoneinfo.ZoneInfoNotFoundError("x"),
        json.JSONDecodeError("m", "doc", 0),
    ]),
    (lambda value: (type(value).__name__, sorted(value.__dict__.items())), 0, [plain]),
    (lambda value: (value.a, type(value).__name__), 2, [slots]),
    (lambda value: (value, value.note, type(value).__name__), 0, [table]),
    (lambda value: (value, value["new"]), 0, [default]),
    (lambda value: (value, value.maxlen), 0, [collections.deque([1, 2], 3)]),
    (lambda value: (value, value.y), 0, [Point(1)]),
    (lambda value: (value, value.is_safe), 0, [uuid.UUID(int=5, is_safe=uuid.SafeUUID.safe)]),
    (lambda value: value("5", base=8), 0, [functools.partial(int, base=8)]),
    (lambda value: (value(3), value.__self__), 0, [[1, 3].count, {3: 4}.get]),
    (lambda value: value(), 0, ["a".upper, (5).bit_length]),
    (lambda value: value("a", "b"), 0, ["".maketrans, str.maketrans]),
    (lambda value: value(b"\1\2", "big"), 0, [int.from_bytes]),
    (lambda value: value(2020, 1, 1).year, 0, [datetime.datetime]),
    (lambda value: (typing.get_origin(value), typing.get_args(value)), 0, [typing.Literal["a", 1], typing.Literal["a"], typing.Annotated[int, "x"]]),
    (lambda value: value.random() == next_number, 0, [generator]),
    (int, 0, [signal.SIGTERM, signal.Signals.SIGINT, signal.SIG_DFL, signal.SIG_IGN]),
    (lambda value: (value.filename, value.date_time, value.comment, value.file_size), 2, [item]),
    (lambda value: (value.read(), value.seek(0)), 2, [io.BytesIO(b"abc"), io.StringIO("a\nb")]),
    (list, 0, [iter([1, 2]), iter((1, 2)), iter("ab"), iter(b"ab"), iter(range(3)), enumerate("ab"), zip([1], [2]), map(abs, [-1])]),
]
DATA = (
    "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"
)

file = io.BytesIO(gzip.decompress(base64.b64decode(DATA)))
for number, (probe, first, values) in enumerate(GROUPS):
    for value in values:
        # Some probes use a value up.
        expected = probe(value)
        for protocol in range(first, 6):
            found = probe(pickle.load(file))
            print(number, protocol, found == expected or found)
print(file.read())
