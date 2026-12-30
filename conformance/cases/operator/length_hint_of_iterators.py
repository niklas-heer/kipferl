# behaviour: operator.length_hint.of-iterators-of-built-in-containers
import operator


def show(name, make):
    iterator = make()
    before = operator.length_hint(iterator)
    next(iterator)
    after = operator.length_hint(iterator)
    rest = list(iterator)
    print(name, before, after, len(rest), operator.length_hint(iterator))


numbers = {1: "a", 2: "b", 3: "c"}
show("list", lambda: iter([1, 2, 3]))
show("tuple", lambda: iter((1, 2, 3)))
show("text", lambda: iter("aäö"))
show("bytes", lambda: iter(b"abc"))
show("dict", lambda: iter(numbers))
show("keys", lambda: iter(numbers.keys()))
show("values", lambda: iter(numbers.values()))
show("items", lambda: iter(numbers.items()))
show("set", lambda: iter({1, 2, 3}))
show("frozenset", lambda: iter(frozenset([1, 2, 3])))
show("range", lambda: iter(range(10, 0, -4)))
show("reversed list", lambda: reversed([1, 2, 3]))
show("reversed tuple", lambda: reversed((1, 2, 3)))
show("reversed range", lambda: reversed(range(3)))
show("reversed dict", lambda: reversed(numbers))
print(iter([1, 2]).__length_hint__())

items = [1, 2]
iterator = iter(items)
backwards = reversed(items)
next(iterator)
items.append(3)
print(operator.length_hint(iterator), operator.length_hint(backwards))
items.clear()
print(operator.length_hint(iterator), operator.length_hint(backwards))
iterator = iter(numbers)
numbers[4] = "d"
print(operator.length_hint(iterator))
