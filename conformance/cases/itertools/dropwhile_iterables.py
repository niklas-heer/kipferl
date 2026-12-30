# behaviour: itertools.dropwhile.any-iterable
import itertools
from collections import deque


def small(value):
    return value < 3


print(list(itertools.dropwhile(small, (1, 2, 3, 1))))
print(list(itertools.dropwhile(small, deque([1, 5]))))
print(list(itertools.dropwhile(small, range(5))))
print(list(itertools.dropwhile(str.isdigit, "12a3")))
print(list(itertools.dropwhile(lambda value: value, [1, "a", 0, 2])))

rest = itertools.dropwhile(small, itertools.count())
print(next(rest), next(rest), next(rest))
print(iter(rest) is rest)
try:
    itertools.dropwhile(small, 5)
except TypeError as error:
    print(type(error).__name__, error.args)
