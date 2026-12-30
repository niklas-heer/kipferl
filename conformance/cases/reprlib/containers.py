# behaviour: reprlib.repr.shortens-each-container-type
import reprlib
from array import array
from collections import OrderedDict, deque

for size in (0, 1, 4, 5, 6, 7, 100):
    numbers = range(size)
    print(reprlib.repr(list(numbers)), reprlib.repr(tuple(numbers)), reprlib.repr(set(numbers)))
    print(reprlib.repr(deque(numbers)), reprlib.repr(array("i", numbers)))
    print(reprlib.repr({number: str(number) for number in numbers}))
print(reprlib.repr({3: "c", 1: "a", 2: "b"}), reprlib.repr({1: 2, "a": 3}), reprlib.repr([1, "a"] * 9))
print(reprlib.repr(OrderedDict((number, number) for number in range(20))))
