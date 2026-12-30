# behaviour: reprlib.repr.stops-at-the-sixth-level
# behaviour: reprlib.repr.survives-a-list-that-holds-itself
import reprlib
from collections import deque

for wrap in (lambda x: [x], lambda x: (x,), lambda x: deque([x]), lambda x: {"k": x}):
    value = 1
    for depth in range(1, 10):
        value = wrap(value)
        if depth > 5:
            print(depth, reprlib.repr(value))
wide = list(range(100))
print(reprlib.repr([wide] * 9))
print(reprlib.repr({"a": wide, "b": tuple(wide), "c": [{1: {2: wide}}]}))
loop = [1]
loop.append(loop)
print(reprlib.repr(loop))
