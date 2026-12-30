# behaviour: typing.NamedTuple.makes-a-class-of-namedtuple
# A class from typing.NamedTuple has the methods and errors of one from
# collections.namedtuple(), in both forms.
import copy
import json
import pickle
import typing


def attempt(function):
    try:
        print(function())
    except (TypeError, ValueError, AttributeError) as error:
        print(type(error).__name__, error)


Point = typing.NamedTuple("Point", [("x", int), ("y", "str")])
print(Point(1, "b"), Point._fields, Point.__annotations__, Point.__name__, Point.__doc__)
print(Point._field_defaults, Point._make([3, 4])._asdict(), Point(1, 2)._replace(x=9))
attempt(lambda: typing.NamedTuple("Empty", [])())
attempt(lambda: typing.NamedTuple("Empty")._fields)
attempt(lambda: typing.NamedTuple("Words", x=int)._fields)
attempt(lambda: typing.NamedTuple("Pairs", (("x", int),))._fields)
attempt(lambda: typing.NamedTuple("Bad", [("_x", int)]))
attempt(lambda: typing.NamedTuple("Bad", [("x", int), ("x", int)]))
attempt(lambda: typing.NamedTuple("Bad", [("def", int)]))
attempt(lambda: typing.NamedTuple("Bad", [("x", int)], y=int))
attempt(lambda: typing.NamedTuple())
attempt(lambda: typing.NamedTuple("Bad", [], 3))


class Pair(typing.NamedTuple):
    """Two numbers."""
    x: int
    y: int = 5

    def total(self):
        return self.x + self.y


class Named(Pair):
    z: int = 3


print(Pair._fields, Pair._field_defaults, Pair._make([1, 2]), Pair(1), Pair(1).total(), Pair.__doc__)
print(Named._fields, Named(1), Named._make((7, 8)), Named(1) == Pair(1))
one = Pair(1)
print(one > Pair(0), one >= (1, 5), one <= (1, 6), one + (3,), (0,) + one, one * 2, 5 in one)
print(one.index(5), one.count(1), one[0:1], len(one), {one: "found"}[(1, 5)], sorted([Pair(2), one]))
print(json.dumps(one), "%d and %d" % one, isinstance(one, tuple))
for protocol in range(6):
    print(pickle.loads(pickle.dumps([one, Named(2)], protocol)))
print(copy.copy(one), copy.deepcopy(one), type(copy.deepcopy(one)).__name__)
attempt(lambda: one._replace(k=1))
attempt(lambda: Pair._make([1]))
attempt(lambda: Pair())
attempt(lambda: Pair(1, 2, 3))
attempt(lambda: Pair(1, x=2))
attempt(lambda: Pair(1, k=2))

match one:
    case Pair(x, y):
        print("by position", x, y)


def default_first():
    class Bad(typing.NamedTuple):
        a: int = 1
        b: int


def underscore():
    class Bad(typing.NamedTuple):
        _a: int = 1


def replaced_method():
    class Bad(typing.NamedTuple):
        a: int = 1

        _replace = None


attempt(default_first)
attempt(underscore)
attempt(replaced_method)
