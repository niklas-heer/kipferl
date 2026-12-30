# behaviour: builtins.dir.names-of-the-current-scope
import os

second = 2
first = 1
print([name for name in dir() if not name.startswith("_")])


def function(b, a=1):
    c = 2

    def inner():
        return a, dir()

    return dir(), inner()


print(function(1))


class Sample:
    value = 1
    names = dir()

    def method(self):
        del self
        return dir()


print(Sample.names)
print(Sample().method())
del first
print("first" in dir(), "second" in dir())
