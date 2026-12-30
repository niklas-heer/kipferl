# behaviour: itertools.cycle.any-iterable
import itertools
from collections import deque


def pair():
    print("first")
    yield 1
    print("second")
    yield 2
    print("end")


for source in [(1, 2), deque([1, 2]), range(2), {"a": 1, "b": 2}, "é1", b"ab"]:
    turns = itertools.cycle(source)
    print([next(turns) for _ in range(5)])

turns = itertools.cycle(pair())
for _ in range(5):
    print(next(turns))
print(list(itertools.cycle(())))
print(iter(turns) is turns)
try:
    itertools.cycle(5)
except TypeError as error:
    print(type(error).__name__, error.args)
