# behaviour: syntax.Assign.unpacks-nested-and-starred-targets
# behaviour: syntax.Assign.evaluates-the-value-before-the-targets
# behaviour: syntax.Tuple.keeps-identity-and-order-of-its-items
# behaviour: syntax.Starred.collects-the-rest-as-a-list
def note(label, value):
    print("eval", label)
    return value


first = second = []
first.append(1)
print(first is second, second)
(a, [b, *c]), d = (1, "xyz"), None
print(a, b, c, d)
*start, last = range(4)
print(start, last)
head, *middle, tail = "ab"
print(head, middle, tail)
a, b = b, a
print(a, b)
# The value comes first, then the targets from left to right.
data = {}
note("dict", data)[note("key", "k")] = note("value", 5)
print(data)
index, items = 0, [10, 20, 30]
index, items[index] = 2, "changed"
print(index, items)
for value in ([1], [1, 2, 3], []):
    try:
        one, two = value
    except ValueError as error:
        print(error)
try:
    x, y, *z = [1]
except ValueError as error:
    print(error)
pair = 1, items
print(pair, pair[1] is items, (), (1,), (1, 2)[::-1], (*pair, *"ab"), len(((),)))
