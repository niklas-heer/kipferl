# behaviour: inspect.signature.classes-methods-and-objects
import dataclasses
import inspect
from abc import ABC


class Plain: ...


class Made:
    def __init__(self, a, b: int = 1): ...

    def method(self, x): ...

    @classmethod
    def build(cls, y): ...

    @staticmethod
    def helper(z): ...


class Child(Made): ...


class New:
    def __new__(cls, size):
        return size


class Call:
    def __call__(self, value, /, *, key=None): ...


class Abstract(ABC): ...


@dataclasses.dataclass
class Point:
    x: int
    y: str = "a"


class Own:
    __signature__ = inspect.Signature([inspect.Parameter("own", inspect.Parameter.KEYWORD_ONLY)])


first = lambda a, /, b=[]: a
print(Made(1).method(2), Made.build(1), Made.helper(1), New(3), Call()(1), first(4))
for item in Plain, Made, Child, New, Call, Call(), Abstract, Point, Own, Made.method, Made(1).method, Made.build, Made.helper, first:
    print(inspect.signature(item))
for item in 5, int, Exception:
    try:
        print(inspect.signature(item))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
for item in Point.__init__, Point.__repr__, Point.__eq__:
    print(inspect.signature(item))
