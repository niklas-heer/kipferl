# behaviour: syntax.Attribute.hooks-are-inherited-and-can-come-later
class Checked:
    def __setattr__(self, name, value):
        if name == "size" and value < 0:
            raise ValueError("size must not be negative")
        super().__setattr__(name, value)

    def __delattr__(self, name):
        print("delete", name)
        super().__delattr__(name)


class Child(Checked):
    def __setattr__(self, name, value):
        super().__setattr__(name, value)
        self.__dict__.setdefault("order", []).append(name)


child = Child()
child.size = 1
child.size += 4
try:
    child.size = -1
except ValueError as error:
    print(type(error).__name__, error)
del child.size
print(child.__dict__)


class Late:
    pass


class LateChild(Late):
    pass


late = LateChild()
late.a = 1
Late.__setattr__ = lambda self, name, value: print("ignored", name, value)
Late.__getattr__ = lambda self, name: "always " + name
late.a = 2
print(late.a, late.b)
del Late.__setattr__, Late.__getattr__
print(late.a)
late.a = 3
print(late.a)


def logged(cls):
    original = cls.__setattr__

    def store(self, name, value):
        print("store", name)
        original(self, name, value)

    cls.__setattr__ = store
    return cls


@logged
class Decorated:
    def __init__(self):
        self.value = 1


print(Decorated().value)
