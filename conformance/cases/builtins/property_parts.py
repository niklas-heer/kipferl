# behaviour: builtins.property.deleter-and-getter
# behaviour: builtins.property.arguments-by-name
# behaviour: builtins.property.missing-parts-are-attribute-errors
# behaviour: builtins.property.decorators-make-copies
class Box:
    def __init__(self):
        self._size = 1

    @property
    def size(self):
        "the size"
        return self._size

    @size.setter
    def size(self, value):
        self._size = value

    @size.deleter
    def size(self):
        print("deleted", self._size)
        self._size = 0

    @property
    def fixed(self):
        return "fixed"

    put = property(None, lambda self, value: print("put", value))
    drop = property(fdel=lambda self: print("drop"))
    named = property(fget=lambda self: "named", doc="a text")
    full = property(lambda self: self._size, lambda self, value: print("full", value), lambda self: print("full deleted"), "all parts")


class Double(Box):
    @Box.size.setter
    def size(self, value):
        self._size = value * 2

    @Box.fixed.getter
    def fixed(self):
        return "double " + super().fixed


box, double = Box(), Double()
box.size = double.size = 5
print(box.size, double.size, box.fixed, double.fixed, box.named, box.full)
del box.size, box.drop, box.full
box.put = 3
box.full = 4
print(box.size, Box.size.__doc__, Box.named.__doc__, Box.full.__doc__, Box.fixed.__doc__)
print(Box.size is Double.size, Box.size.fget is Double.size.fget, Box.put.fget, Box.fixed.fset, Box.fixed.fdel)
for name in ("fixed", "put", "drop"):
    for action in (lambda: getattr(box, name), lambda: setattr(box, name, 1), lambda: delattr(box, name)):
        try:
            print(name, action())
        except AttributeError as error:
            print(type(error).__name__, error)
