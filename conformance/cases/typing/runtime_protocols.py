# behaviour: typing.runtime_checkable.compares-the-members
from typing import Protocol, runtime_checkable


class Closable(Protocol):
    def close(self):
        return "closed"


class Named(Protocol):
    name: str

    def rename(self, name): ...


class Sized(Protocol):
    def __len__(self): ...


print(runtime_checkable(cls=Closable) is Closable)
runtime_checkable(cls=Named)
runtime_checkable(Sized)


class File:
    def close(self): ...


class Blocked(File):
    close = None


class Person:
    def __init__(self):
        self.name = "Ada"

    def rename(self, name): ...


class Explicit(Closable):
    pass


class Lazy:
    def __init__(self):
        self.close = print


print(Explicit().close(), File().close(), Person().rename("x"), Closable.close(1), Named.rename(1, 2), Sized.__len__(1))
for item in File(), Blocked(), Person(), Explicit(), Lazy(), [], {}, 5, "text":
    print(type(item).__name__, isinstance(item, Closable), isinstance(item, Named), isinstance(item, Sized))
print(issubclass(File, Closable), issubclass(Person, Closable), issubclass(list, Sized), issubclass(Lazy, Closable))
for kinds in (int, Closable), (str, Named):
    print([type(item).__name__ for item in (File(), 3, "text", Person()) if isinstance(item, kinds)])
for call in lambda: issubclass(Person, Named), lambda: runtime_checkable(cls=File), lambda: runtime_checkable(3):
    try:
        print(call())
    except TypeError as error:
        print(error)
