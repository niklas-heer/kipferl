# behaviour: array.array.shows-its-type-and-contents
from array import array

for typecode in "bBhHiIlLqQ":
    print(array(typecode), array(typecode, [1, 2]), repr(array(typecode, (0, 127))))
print(array("b", [-1, -128]), array("q", [-(2**62)]))

for typecode in "fd":
    print(array(typecode), array(typecode, [1, 2.5, -0.0, 0.1, 1e-7, 1e10, 1 / 3]))
    print(array(typecode, [float("inf"), float("-inf"), float("nan")]))

numbers = array("i", [1, 2])
numbers.append(3)
print(str(numbers), f"{numbers} {numbers!r}", "%s %r" % (numbers, numbers), [numbers, {"k": numbers}])
print(numbers[1:], numbers + numbers, numbers * 2)


class Samples(array):
    pass


print(Samples("i"), Samples("d", [1]))
