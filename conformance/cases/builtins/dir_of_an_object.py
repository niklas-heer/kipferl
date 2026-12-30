# behaviour: builtins.dir.sorted-names-of-an-object
import textwrap


class Parent:
    z = 1

    def __init__(self):
        self.b = 2


class Child(Parent):
    a = 1


class Own:
    def __dir__(self):
        return ("z", "b", "b")


class NoList:
    def __dir__(self):
        return 5


class Mixed:
    def __dir__(self):
        return [2, "a"]


def public(names):
    return [name for name in names if not name.startswith("_")]


print(public(dir(Child())))
print(public(dir(Child)))
print(dir(Own()), public(dir(Own)))
print(public(dir([1])))
print(public(dir({})))
print(public(dir(True)))
print("dedent" in dir(textwrap), "append" in dir(list), "__len__" in dir(""))
for value in (NoList(), Mixed()):
    try:
        print(dir(value))
    except TypeError as error:
        print(error)
try:
    dir(1, 2)
except TypeError as error:
    print(error)
