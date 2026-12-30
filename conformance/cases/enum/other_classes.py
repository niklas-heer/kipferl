# behaviour: enum.Enum.leaves-other-classes-alone
from collections.abc import Iterable, Sized
from enum import Enum


class Color(Enum):
    RED = 1


class Loud(dict):
    def __getitem__(self, key):
        return str(dict.__getitem__(self, key)) + "!"

    def __len__(self):
        return dict.__len__(self) + 10

    def __repr__(self):
        return "Loud" + dict.__repr__(self)


loud = Loud(a=1)
print(list(Color), len(Color), loud["a"], len(loud), loud, bool(Loud), str.__len__("abc"), int.__repr__(5))
print(isinstance(5, Iterable), isinstance(5, Sized), isinstance(loud, Iterable), isinstance(Color.RED, Sized), Loud.__name__)
for action in (lambda: len(Loud), lambda: iter(int), lambda: "a" in Loud):
    try:
        action()
    except TypeError as error:
        print(error)
