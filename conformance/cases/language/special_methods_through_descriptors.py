# behaviour: builtins.property.gives-a-special-method
# behaviour: builtins.classmethod.gives-a-special-method
# behaviour: builtins.staticmethod.gives-a-special-method
import array
import math
import operator


def add_in_place(value):
    value += 1
    return value


def enter(value):
    with value as entered:
        return entered


def loop(value):
    return [item for item in value]


methods = {
    "__bool__": (False, bool),
    "__len__": (0, bool),
    "__int__": (5, int),
    "__float__": (2.5, float),
    "__index__": (4, operator.index),
    "__complex__": (2j, complex),
    "__str__": ("text", str),
    "__repr__": ("shown", repr),
    "__bytes__": (b"b", bytes),
    "__hash__": (7, hash),
    "__format__": ("formatted", format),
    "__iter__": (iter, loop),
    "__next__": ("next", next),
    "__contains__": (False, lambda value: operator.contains(value, 1)),
    "__getitem__": ("item", lambda value: value[1]),
    "__call__": ("called", lambda value: value(1, 2)),
    "__add__": ("add", lambda value: value + 1),
    "__radd__": ("radd", lambda value: 1 + value),
    "__iadd__": ("iadd", add_in_place),
    "__lt__": ("less", lambda value: value < 1),
    "__neg__": ("negative", lambda value: -value),
    "__round__": ("rounded", round),
    "__divmod__": ("divided", lambda value: divmod(value, 1)),
    "__reversed__": ("reversed", reversed),
    "__length_hint__": (3, operator.length_hint),
    "__floor__": ("floor", math.floor),
    "__getattr__": ("missing", lambda value: value.missing),
    "__enter__": ("entered", enter),
}


def answer(result):
    if result is iter:
        return lambda *arguments: iter([len(arguments)])
    return lambda *arguments: result


def use(kind, wrap):
    for name, (result, action) in methods.items():
        function = answer(result)
        names = {name: wrap(function)}
        if name == "__enter__":
            names["__exit__"] = wrap(answer(None))
        print(kind, name, action(type("Example", (), names)()))


use("property", lambda function: property(lambda self: function))
use("classmethod", classmethod)
use("staticmethod", staticmethod)


class Counter:
    def count(self, *arguments):
        self.seen = arguments
        return len(arguments)


counter = Counter()


class Bound:
    __len__ = counter.count


class OfClass:
    __len__ = classmethod(lambda *arguments: len(arguments))


class Missing(dict):
    __missing__ = classmethod(lambda cls, key: (cls.__name__, key))


print(len(Bound()), counter.seen, len(OfClass()), Missing()["x"])


class Named:
    __set_name__ = classmethod(lambda cls, owner, name: print(cls.__name__, owner.__name__, name))


class NamedByProperty:
    @property
    def __set_name__(self):
        return lambda owner, name: print("property", owner.__name__, name)


class NamedByStatic:
    __set_name__ = staticmethod(lambda owner, name: print("static", owner.__name__, name))


class Owner:
    one = Named()
    two = NamedByProperty()
    three = NamedByStatic()


class Base:
    __init_subclass__ = staticmethod(lambda **keywords: print("static", keywords))


class Derived(Base, size=2):
    pass


class Item:
    __class_getitem__ = staticmethod(lambda key: ("static", key))


class Made:
    __new__ = classmethod(lambda *arguments: len(arguments))


class Number:
    __index__ = property(lambda self: lambda: 3)
    __float__ = property(lambda self: lambda: 1.5)


print(Item[3], Made(1, 2), array.array("i", [Number()])[0], array.array("d", [Number()])[0])


class Delegate:
    send = property(lambda self: lambda value: ("sent", value))
    __iter__ = lambda self: self
    __next__ = lambda self: "first"


def delegate():
    yield from Delegate()


generator = delegate()
print(next(generator), generator.send(5))
