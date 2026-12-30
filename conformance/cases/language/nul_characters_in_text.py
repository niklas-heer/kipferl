# behaviour: syntax.In.compares-behind-a-nul
# behaviour: builtins.str.format.nul-in-names-and-specs
# behaviour: builtins.compile.refuses-a-nul
# behaviour: builtins.getattr.name-with-a-nul
import sys


def has(items, value):
    return value in items


left, right = "a\0b", "a\0c"
print(has([right], left), has((right,), left), has({right}, left), [left].count(right), left is right)
print([left] == [right], ("x", left) == ("x", right), {1: left} == {1: right}, [left] < [right])
print(has(["", "\0\0"], "\0"), has(["\0"], ""), id(left) == id(right), len({left: 1, right: 2, "a": 3}))
items = [right, left, "a", "a\0"]
items.remove(left)
print(items, items.index("a"), sorted([right, left, "a\0", "a"]))


def show(function):
    try:
        print(ascii(function()))
    except (AttributeError, KeyError, SyntaxError, TypeError, ValueError) as error:
        print(type(error).__name__, ascii(str(error)))


show(lambda: "{a\0b} {0[a\0b]}".format({"a\0b": 7}, **{"a\0b": 5}))
show(lambda: "{0.a\0b}".format(1))
show(lambda: "{\0}".format(1))
show(lambda: "%\0d" % 1)
show(lambda: "%5\0" % 1)
show(lambda: format(1, "\0"))
show(lambda: format("a", "\0"))
show(lambda: format(1.5, "\0"))
show(lambda: format(1, "é"))
show(lambda: "{:\0>5}|{:\0^4}".format(1, "ab"))
show(lambda: compile("1\0+2", "f", "eval"))
show(lambda: compile("1", "f\0", "eval"))
show(lambda: compile("1", "f", "eval\0x"))


class Box:
    pass


def documented():
    "before\0after"
    return 1


box = Box()
setattr(box, "a\0b", 1)
setattr(box, "a\0c", 2)
print(sorted(box.__dict__.items()), getattr(box, "a\0c"), documented(), ascii(documented.__doc__))
show(lambda: getattr(box, "a"))
show(lambda: getattr(box, "x\0y"))
show(lambda: getattr(box, "__class__\0"))
show(lambda: getattr(Box, "__name__\0"))
show(lambda: setattr(Box, "__name__", "a\0b"))
show(lambda: int("7", **{"base\0": 8}))
show(lambda: documented(**{"a\0": 1}))
sys.stdout.write("one\0two\n")
