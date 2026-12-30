# behaviour: reprlib.Repr.uses-its-own-limits-and-indent
# behaviour: reprlib.Repr.lets-a-subclass-format-a-type
import reprlib
from array import array
from collections import deque

short = reprlib.Repr(
    maxlevel=2, maxtuple=1, maxlist=2, maxarray=2, maxdict=1, maxset=2,
    maxdeque=2, maxstring=10, maxlong=7, maxother=12, fillvalue="~~",
)
numbers = range(9)
for value in (
    list(numbers), tuple(numbers), array("i", numbers), {1: 2, 3: 4}, set(numbers), deque(numbers),
    "z" * 40, 123456789, 1.23456789012345, [[[[1]]]], ((((1,),),),), {1: {2: {3: 4}}},
):
    print(short.repr(value))
short.maxlist = 3
print(short.repr(list(numbers)), reprlib.aRepr.maxlist, reprlib.repr(list(numbers)))

for indent in (None, 0, 2, "--"):
    print(reprlib.Repr(indent=indent, maxlist=3).repr([1, ["a", (3,)], {"k": {4, 5}}, 6]))
for indent in (-1, 1.5):
    try:
        reprlib.Repr(indent=indent).repr([1])
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)


class Point:
    pass


class Custom(reprlib.Repr):
    def repr_Point(self, value, level):
        return f"<point at level {level}>"

    def repr_float(self, value, level):
        return f"{value:.2f}"


print(Custom().repr([Point(), [Point(), 1.23456], {"p": Point()}]))
