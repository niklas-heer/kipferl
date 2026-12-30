# behaviour: operator.abs.asks-the-object-like-the-operators
import operator


class Loud:
    def __pos__(self):
        return "pos"

    def __abs__(self):
        return "abs"

    def __index__(self):
        return 7

    __getitem__ = None

    def __add__(self, other):
        return ("add", type(other).__name__)

    def __iadd__(self, other):
        return ("iadd", type(other).__name__)


class Broken:
    def __index__(self):
        return "7"


def show(call):
    try:
        print(repr(call()))
    except Exception as error:
        print(type(error).__name__, error)


loud, nan = Loud(), float("nan")
for function in (operator.pos, operator.abs, operator.index):
    for value in (loud, True, -3, -2.5, "a", None, Broken()):
        show(lambda: function(value))
for function in (operator.concat, operator.iconcat):
    for left, right in (((1,), (2,)), ([1], [2]), ("a", "b"), (b"a", b"b"), (loud, 1), (loud, loud), (loud, [1]), ([1], "ab"),
                        (1, 2), ({}, {}), ((1,), [2])):
        show(lambda: function(left, right))
values = [1]
print(operator.iconcat(values, (2, 3)) is values, values)
for function in (operator.countOf, operator.indexOf):
    for left, right in (((1, 2, 1), 1), ("banana", "a"), (iter([3, 4]), 4), ({1: 2}, 1), ([nan], nan),
                        ([1], 2), (5, 5), (range(4), 3)):
        show(lambda: function(left, right))
print(operator.ipow(3, 4))
