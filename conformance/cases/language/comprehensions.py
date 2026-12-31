# behaviour: syntax.ListComp.nests-loops-and-conditions-from-left-to-right
# behaviour: syntax.ListComp.has-names-of-its-own
# behaviour: syntax.GeneratorExp.runs-only-as-far-as-somebody-asks
# behaviour: syntax.GeneratorExp.takes-the-first-iterable-at-once
# behaviour: syntax.DictComp.last-value-of-a-key-wins
# behaviour: syntax.SetComp.keeps-each-value-once
x = "outside"
print([x * 2 for x in range(3)], x)
print([(a, b) for a in range(4) if a % 2 for b in "xy" if (a, b) != (1, "y")])
print([[row[i] for row in [[1, 2], [3, 4]]] for i in range(2)])
print([name for name, *_ in ["ab", "c"]], [y for x in [[1], [], [2, 3]] for y in x])


def show(value):
    print("make", value)
    return value * 10


lazy = (show(n) for n in range(4) if n != 1)
print("nothing yet")
print(next(lazy), next(lazy))
print(sum(lazy), list(lazy))
source = [1, 2]
later = (n for n in source)
source = [9]
print(list(later))


def doubled(values):
    return (n * 2 for n in values)


print(list(doubled([4])))
try:
    doubled(5)
except TypeError as error:
    print(error)
factor = 2
scaled = (n * factor for n in (1, 2))
factor = 100
print(list(scaled), any(n > 1 for n in [0, 2, 3]), max((len(w) for w in ["a", "bbb"]), default=0))
print({key.lower(): value for key, value in [("A", 1), ("b", 2), ("a", 3)]})
print(sorted({n % 3 for n in range(10)}), len({n % 2 for n in range(9)}))


class Shop:
    prices = [1, 2]
    doubled = [price * 2 for price in prices]


print(Shop.doubled)
print([(lambda: n)() for n in range(3)], [f() for f in [lambda: n for n in range(3)]])
