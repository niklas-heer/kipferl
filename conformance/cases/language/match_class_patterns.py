# behaviour: syntax.MatchClass.knows-virtual-subclasses
from collections import deque, namedtuple
from collections.abc import Callable, Mapping, Sequence


class Named:
    pass


def make_class():
    class str(Named):
        __match_args__ = ("size",)
        size = 9

    return str


Text = make_class()


def kind(value):
    match value:
        case Mapping():
            return "Mapping"
        case tuple():
            return "tuple"
        case Sequence():
            return "Sequence"
        case int(number):
            return "int", number
        case Text(size):
            return "Text", size
        case Callable():
            return "Callable"
    return "other"


for value in ({}, [], (), "a", deque(), namedtuple("P", "a")(1), range(1), 3, True, 2.5, Text(), print, {1}):
    print(kind(value))
