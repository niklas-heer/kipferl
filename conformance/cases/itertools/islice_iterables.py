# behaviour: itertools.islice.any-iterable
import itertools
from array import array
from collections import deque


def numbers():
    n = 0
    while True:
        yield n
        n += 1


class Letters:
    def __iter__(self):
        return iter("abcdef")


print(list(itertools.islice((1, 2, 3, 4), 1, 3)))
print(list(itertools.islice(deque([1, 2, 3, 4]), 2)))
print(list(itertools.islice(array("i", [1, 2, 3, 4]), 1, None)))
print(list(itertools.islice({"a": 1, "b": 2, "c": 3}, 2)))
print(list(itertools.islice({"a": 1, "b": 2}.items(), 1)))
print(list(itertools.islice(range(10), 1, 8, 3)))
print(list(itertools.islice("héllo", 1, 3)))
print(list(itertools.islice(b"abc", 2)))
print(list(itertools.islice(Letters(), 0, None, 2)))
print(list(itertools.islice(numbers(), 5, 8)))
print(list(itertools.islice([1, 2, 3], None)))
print(list(itertools.islice([1, 2, 3], None, None, None)))
print(list(itertools.islice([1, 2, 3], 5, 9)))

# It takes no more than it needs, and only when asked.
source = numbers()
part = itertools.islice(source, 1, 6, 2)
print(next(source))
print(next(part), next(part), next(source))
print(list(part), next(source))
print(iter(part) is part)
