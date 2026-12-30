# behaviour: os.PathLike.accepts-any-class-with-fspath
import os
import pathlib


class Folder:
    def __fspath__(self):
        return "/tmp"


class Child(Folder):
    pass


class Nothing:
    __fspath__ = None


class Derived(os.PathLike):
    def __fspath__(self):
        return "derived"


class Incomplete(os.PathLike):
    pass


print(isinstance(Folder(), os.PathLike), issubclass(Child, os.PathLike), isinstance(Derived(), os.PathLike))
print(isinstance("a", os.PathLike), isinstance(5, os.PathLike), isinstance(Nothing(), os.PathLike), issubclass(Folder, Derived))
print(isinstance(pathlib.Path("a"), os.PathLike), issubclass(pathlib.PurePath, os.PathLike), isinstance(Folder(), pathlib.PurePath))
print(os.fspath(Child()), os.fspath(Derived()))
for cls in (Incomplete, os.PathLike):
    try:
        cls()
    except TypeError as error:
        print(error)
