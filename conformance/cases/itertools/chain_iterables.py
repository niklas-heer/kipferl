# behaviour: itertools.chain.any-iterable
import itertools
from array import array
from collections import deque


def pair():
    yield "x"
    yield "y"


print(list(itertools.chain((1, 2), deque([3]), array("i", [4]), range(5, 7), {7: 0}, b"\x08")))
print(list(itertools.chain(pair(), "éa", iter([1]), {"k": 1}.values())))
print(list(itertools.chain()))
print(list(itertools.chain((1, 2))))
print(list(itertools.chain.from_iterable([[1], (2, 3), "ab"])))
print(list(itertools.chain.from_iterable(iter(["ab", "c"]))))

joined = itertools.chain([1, 2], itertools.count(10))
print(next(joined), next(joined), next(joined), next(joined))
print(iter(joined) is joined)

late = itertools.chain([1], 5)
print(next(late))
try:
    print(next(late))
except TypeError as error:
    print(type(error).__name__, error.args)
