# behaviour: builtins.dict.fromkeys-makes-an-object-of-the-class
from collections import OrderedDict


class Counts(dict):
    def __setitem__(self, key, value):
        super().__setitem__(key, value + 1)


print(type(Counts.fromkeys("ab", 1)).__name__, Counts.fromkeys("ab", 1), type(OrderedDict.fromkeys("ab")).__name__)
print(dict.fromkeys(["a", "b"]), dict.fromkeys("aa", 0), {}.fromkeys((1, 2), "x"))
for values in ((), (5,), ([[]],)):
    try:
        print(dict.fromkeys(*values))
    except TypeError as error:
        print(type(error).__name__, error)
