# behaviour: builtins.classmethod.asks-a-descriptor-behind-it
class Flags:
    _names = ["a"]

    @classmethod
    @property
    def ready(cls):
        return False

    @classmethod
    @property
    def names(cls):
        return cls._names

    @classmethod
    @staticmethod
    def static(*arguments):
        return arguments

    @classmethod
    @classmethod
    def twice(cls, *arguments):
        return cls.__name__, arguments

    @staticmethod
    @property
    def kept(self):
        return self


class More(Flags):
    _names = ["b"]

    def through_super(self):
        return super().ready, super().names, super().static(1), super().twice(1)

    @classmethod
    def class_through_super(cls):
        return super().ready, super().names, super().static(1), super().twice(1)


for owner in (Flags, Flags(), More, More()):
    print(owner.ready, not owner.ready, owner.names, owner.static(1), owner.twice(1), type(owner.kept).__name__)
print(More().through_super(), More.class_through_super(), getattr(More, "ready"))
print(Flags.__dict__["ready"].__get__(None, More), Flags.__dict__["names"].__get__(More()), Flags.kept.fget(3))


class Descriptor:
    def __get__(self, instance, owner=None):
        return instance, owner


class Held:
    value = classmethod(Descriptor())
    convert = classmethod(str)
    size = classmethod(len)


print(Held.value, Held().value, Held.convert())
try:
    Held.size()
except TypeError as error:
    print(type(error).__name__, error)


class Broken:
    @classmethod
    @property
    def value(cls):
        raise AttributeError("no value in " + cls.__name__)


try:
    Broken.value
except AttributeError as error:
    print(type(error).__name__, error)
