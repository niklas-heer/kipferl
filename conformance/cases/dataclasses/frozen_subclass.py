# behaviour: dataclasses.dataclass.frozen-class-with-subclasses-and-hooks
import copy
import pickle
from dataclasses import dataclass, replace


@dataclass(frozen=True)
class Point:
    x: int
    y: int = 2


class Named(Point):
    pass


@dataclass(frozen=True)
class Space(Point):
    z: int = 3


@dataclass
class Logged:
    size: int = 1

    def __setattr__(self, name, value):
        print("set", name, value)
        super().__setattr__(name, value)


named = Named(1)
named.name = "free"
print(named.__dict__, Logged(4), replace(Space(1), z=9))
print(copy.deepcopy(Space(5)), pickle.loads(pickle.dumps(Space(6))), hash(Space(1)) == hash(Space(1)))
for change in (
    lambda: setattr(named, "x", 2),
    lambda: delattr(named, "y"),
    lambda: setattr(Point(1), "other", 2),
    lambda: delattr(Point(1), "other"),
    lambda: setattr(Space(1), "x", 2),
):
    try:
        change()
    except AttributeError as error:
        print(type(error).__name__, error)
