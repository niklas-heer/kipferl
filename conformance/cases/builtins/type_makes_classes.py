# behaviour: builtins.type.makes-a-class-from-a-name-bases-and-names
class Plugin:
    found = []

    def __init_subclass__(cls, **options):
        cls.found.append((cls.__name__, options))

    def describe(self):
        return f"{type(self).__name__} {self.size}"


class Named:
    def __set_name__(self, owner, name):
        self.label = f"{owner.__name__}.{name}"


names = {"size": 3, "field": Named(), "double": lambda self: self.size * 2}
Small = type("Small", (Plugin,), names, fast=True)
names["size"] = 9
print(Small, Small.__module__, Small.__qualname__, Small.__bases__, Small.found)
print(Small().describe(), Small().double(), Small.field.label, isinstance(Small(), Plugin))
Failure = type("Failure", (ValueError,), {"code": 7})
try:
    raise Failure("broken")
except ValueError as error:
    print(repr(error), error.code)
Moved = type("Moved", (), {"__module__": "shop.items", "__qualname__": "Shop.Moved", "__doc__": "Text."})
print(Moved, Moved.__name__, Moved.__doc__)
Moved.__name__, Moved.__qualname__, Moved.__module__ = "Other", "Other", "store"
print(Moved, Moved.__name__)
for arguments in [("a", ()), (1, (), {}), ("a", [], {}), ("a", (), 5), ("a", (bool,), {})]:
    try:
        type(*arguments)
    except TypeError as error:
        print(error)
