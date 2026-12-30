# behaviour: builtins.type.is-the-class-attribute
class Base:
    def name(self):
        return self.__class__.__name__


class Derived(Base):
    pass


print(Derived().name(), Base().__class__ is Base)
for value in [1, 1.5, True, None, "a", b"b", [1], (1,), {1: 2}, {1}, range(3), Derived(), ValueError("x")]:
    print(value.__class__, value.__class__ is type(value), isinstance(value, value.__class__))
print(int.__class__, Base.__class__, type.__class__)
print(getattr("a", "__class__") is str)
print(Derived().__class__().name())


class Proxy:
    @property
    def __class__(self):
        return int


print(Proxy().__class__, type(Proxy()) is Proxy)
