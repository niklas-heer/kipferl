# behaviour: enum.Enum.turns-class-attributes-into-members
import copy
from enum import Enum


class Color(Enum):
    """Colors."""

    RED = 1
    GREEN = "g"
    BLUE = (3, 4)
    CRIMSON = 1
    limit = property(lambda self: len(self.name))

    def describe(self):
        return f"{self.name.title()} is {self.value!r}"

    @classmethod
    def default(cls):
        return cls.GREEN

    @staticmethod
    def count():
        return 3


print(Color.RED, repr(Color.RED), Color.RED.name, Color.RED.value, type(Color.RED) is Color, isinstance(Color.RED, Color))
print(list(Color), len(Color), [color.name for color in reversed(Color)], Color.CRIMSON is Color.RED, bool(Color))
print(Color(1), Color("g"), Color((3, 4)), Color(Color.RED), Color["BLUE"], Color.CRIMSON.name, Color)
print(dict(Color.__members__), Color.RED in Color, 1 in Color, 99 in Color, Color.__name__, Color.__doc__)
print(Color.RED == Color.RED, Color.RED == 1, Color.RED != Color.GREEN, Color.RED is Color(1), {Color.RED: "r"}[Color(1)])
print(Color.BLUE.describe(), Color.default(), Color.count(), Color.RED.limit, copy.deepcopy(Color.RED) is Color.RED)
print(f"{Color.RED} {Color.RED!r} {Color.RED:>12}|", "%s" % Color.GREEN, str(Color.BLUE), hash(Color.RED) == hash("RED"))
for action in (lambda: Color(5), lambda: Color["PINK"], lambda: Color("RED")):
    try:
        action()
    except (ValueError, KeyError) as error:
        print(type(error).__name__, error)
try:
    Color.RED.value = 2
except AttributeError as error:
    print(type(error).__name__, error)
