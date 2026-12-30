# behaviour: builtins.isinstance.takes-no-tuple-from-an-attribute
# behaviour: json.dumps.takes-no-value-from-an-attribute
# behaviour: builtins.set.attributes-of-a-subclass-are-its-own
# behaviour: collections.deque.attributes-of-a-subclass-are-its-own
import array
import collections
import enum
import json
import time


class Holder:
    _kipferl_base = tuple

    def __init__(self, value):
        self._kipferl_native = value


class Level(enum.IntEnum):
    LOW = 1


def show(function):
    try:
        print(function())
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)


def shape(value):
    match value:
        case [_, _]:
            return "sequence"
        case _:
            return "something else"


show(lambda: isinstance(1, Holder((int,))))
show(lambda: isinstance(1, (str, Holder((int,)))))
show(lambda: isinstance(Holder((1,)), tuple))
show(lambda: json.dumps(Holder((1, 2))))
show(lambda: json.dumps({Holder("a"): 1}))
show(lambda: time.mktime(Holder((2020, 1, 1, 0, 0, 0, 0, 0, 0))))
show(lambda: Level.LOW == Holder(1))
show(lambda: "%s-%s" % Holder((1, 2)))
print(shape(Holder((1, 2))), shape((1, 2)))


class Names(set):
    def __init__(self, *values):
        self._a = "before"
        super().__init__(*values)
        self._a = self._items = "own"


names = Names([1, 2])
names.add(3)
print(sorted(names), len(names), sorted(names | {4}), 3 in names, names._a, names._items)


class Recent(collections.deque):
    def __init__(self, *values):
        super().__init__(*values)
        self._items = self._head = self._maxlen = "own"


recent = Recent([1, 2])
recent.append(3)
recent.appendleft(0)
print(list(recent), len(recent), recent.maxlen, recent.popleft(), recent._items, recent._head, recent._maxlen)


class Numbers(array.array):
    pass


numbers = Numbers("i", [1, 2])
numbers._values = "own"
numbers.append(3)
print(numbers.tolist(), numbers._values)
