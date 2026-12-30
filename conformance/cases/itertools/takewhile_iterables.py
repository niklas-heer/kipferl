# behaviour: itertools.takewhile.any-iterable
import itertools
from collections import deque


def small(value):
    return value < 3


print(list(itertools.takewhile(small, (1, 2, 3, 1))))
print(list(itertools.takewhile(small, deque([1, 5]))))
print(list(itertools.takewhile(small, range(9))))
print(list(itertools.takewhile(str.isdigit, "12a3")))
print(list(itertools.takewhile(lambda value: value, [1, "a", 0, 2])))

source = itertools.count()
taken = itertools.takewhile(small, source)
print(next(taken), next(source), next(taken))
print(list(taken), list(taken), next(source))
print(iter(taken) is taken)
try:
    itertools.takewhile(small, 5)
except TypeError as error:
    print(type(error).__name__, error.args)
