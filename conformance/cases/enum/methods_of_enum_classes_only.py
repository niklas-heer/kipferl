# behaviour: enum.Enum.other-classes-lack-its-methods
import enum
import types


class Colour(enum.Enum):
    RED = 1
    BLUE = 2


class Plain:
    pass


class Pair:
    def __len__(self):
        return 2

    def __getitem__(self, index):
        return index * 10


def iterates(cls):
    try:
        cls.__iter__
    except AttributeError as error:
        return type(error).__name__
    return "yes"


def has_length(cls):
    try:
        cls.__len__
    except AttributeError as error:
        return type(error).__name__
    return "yes"


for cls in (Colour, enum.Flag, Plain, Pair):
    print(cls.__name__, iterates(cls), has_length(cls))

print(list(reversed({1: "a", 2: "b"})))
print([item for item in reversed(Pair())])
print(list(reversed(Colour)))
print(list(reversed(types.MappingProxyType({0: "x", 1: "y"}))))
print(list(reversed(Colour.__members__)))
try:
    Plain.__len__
except AttributeError as error:
    print(type(error).__name__, error)
