# behaviour: pickle.dumps.of-named-tuples-made-by-a-call
# The class knows the module that made it, so pickle finds it there.
import collections
import copy
import pickle
import typing

Point = typing.NamedTuple("Point", [("x", int), ("y", str)])
Size = collections.namedtuple("Size", "width height", defaults=[1])

print(Point.__module__, Point.__qualname__, Size.__module__)
for protocol in range(6):
    data = pickle.dumps([Point(1, "b"), Size(2)], protocol)
    point, size = pickle.loads(data)
    print(protocol, point, type(point) is Point, size, type(size) is Size)
print(copy.copy(Point(1, "b")), copy.deepcopy(Point([1], "b")))
