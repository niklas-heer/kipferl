# behaviour: syntax.Match.recognises-sequences-and-mappings-by-their-type
import os
import time
from array import array
from collections import ChainMap, Counter, OrderedDict, UserDict, UserList, defaultdict, deque, namedtuple
from collections.abc import Mapping as AbstractMapping
from collections.abc import Sequence as AbstractSequence
from types import MappingProxyType
from typing import NamedTuple


class Sequence:
    """Has only the name of a sequence."""

    def __len__(self):
        return 1

    def __getitem__(self, index):
        return 5


class Mapping:
    """Has only the name of a mapping."""


class Registered(Sequence):
    pass


class RegisteredChild(Registered):
    pass


AbstractSequence.register(Registered)


class RegisteredMapping:
    def __len__(self):
        return 1

    def get(self, key, default=None):
        return default

AbstractMapping.register(RegisteredMapping)


class Numbers(AbstractSequence):
    def __len__(self):
        return 2

    def __getitem__(self, index):
        return (5, 6)[index]


class Typed(NamedTuple):
    x: int


def kind(value):
    match value:
        case []:
            return "empty sequence"
        case [first, *_]:
            return "sequence", first
        case {"a": item}:
            return "mapping", item
        case {}:
            return "mapping"
    return "neither"


Plain = namedtuple("Plain", "a b")
for value in (
    [], (1, 2), range(3), range(0), deque([4]), array("i", [7]), Plain(1, 2), Typed(3), UserList([1]),
    Numbers(), Registered(), RegisteredChild(), time.gmtime(0), os.stat("/").__class__(range(10)),
    {}, {"a": 1}, OrderedDict(a=1), defaultdict(int), Counter("a"), ChainMap({"a": 2}), UserDict(a=3),
    MappingProxyType({"a": 4}), RegisteredMapping(), {"a": 1}.keys(),
    "ab", b"ab", bytearray(b"ab"), {1}, 3, None, Sequence(), Mapping(),
):
    print(kind(value))
created = defaultdict(int)
print(kind(created), len(created))
