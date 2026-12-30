# behaviour: traceback.format_exc.names-the-module-of-the-exception
import json
import subprocess
import traceback


class Outer(Exception):
    class Inner(Exception):
        pass


class Renamed(ValueError):
    __module__ = "other.place"
    __qualname__ = "Group.Renamed"


class Child(Renamed):
    pass


class Moved(Exception):
    pass


def local_class():
    class Local(Exception):
        pass

    return Local


def show(error):
    try:
        raise error
    except Exception as raised:
        print(type(raised), traceback.format_exc().splitlines()[-1])


Moved.__module__ = "library"
for error in (ValueError(1), Outer("a"), Outer.Inner("b"), local_class()("c"), Renamed("d"), Child("e"), Moved(), subprocess.CalledProcessError(2, "x"), OSError(2, "no")):
    show(error)
print(Moved.__module__, Moved().__module__, Renamed.__module__, Child.__module__, Child().__module__)
try:
    json.loads("{")
except ValueError as error:
    print(type(error).__name__, traceback.format_exc().splitlines()[-1])
