# behaviour: dataclasses.dataclass.generates-init-repr-and-eq
# known-failure: != does not use __eq__ of a dataclass, so equal objects count as different
# known-signature: stdout line 2: expected 'True False False False', got 'True False False True'
from dataclasses import dataclass


@dataclass
class Point:
    x: int
    y: int = 2
    name: str = "p"


print(Point(1), Point(1, 3, name="q"), repr(Point("a")))
print(Point(1) == Point(1, 2), Point(1) == Point(2), Point(1) == (1, 2, "p"), Point(1) != Point(1))
print(Point.y, Point.__match_args__)
for call in (lambda: Point(), lambda: Point(1, 2, "n", 4), lambda: Point(1, x=2), lambda: Point(1, z=2)):
    try:
        call()
    except TypeError as error:
        print(type(error).__name__)
try:
    hash(Point(1))
except TypeError as error:
    print(error)


@dataclass
class Empty:
    pass


print(Empty(), Empty() == Empty())


@dataclass
class Own:
    x: int = 1

    def __repr__(self):
        return "own"

    def double(self):
        return self.x * 2


print(Own(4), Own(4).double())
