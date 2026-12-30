# behaviour: random.seed.accepts-floats-and-bytearrays
# behaviour: random.seed.rejects-other-types
import random

for value in (0.0, 1.0, 2.5, -2.5, 0.1, 1e-300, 1e300, 5e-324, float("inf"), float("-inf"), 2.0**61, -1.0):
    random.seed(value)
    print(value, random.random(), random.randrange(10**12))
for value in (bytearray(), bytearray(b"abc"), bytearray(range(256))):
    random.seed(value)
    print(len(value), random.random(), random.Random(value).random())
random.seed(b"abc")
print(random.random())
for value in ((1, 2), [1], {}, object):
    try:
        random.seed(value)
    except TypeError as error:
        print(type(error).__name__, error)
