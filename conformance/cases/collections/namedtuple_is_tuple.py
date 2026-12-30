# behaviour: collections.namedtuple.makes-real-tuples
# known-failure: classes cannot extend tuple, so % formatting does not see one
# known-signature: TypeError: %d format: a real number is required, not Size
import json
from collections import namedtuple


class Size(namedtuple("Size", "width height")):
    __slots__ = ()

    @property
    def area(self):
        return self.width * self.height


size = Size(3, 4)
print(isinstance(size, tuple), issubclass(Size, tuple), size, size.area, size[0:1], size + (5,), json.dumps(size))
print(tuple(size), size.count(3), size.index(4), "%dx%d" % size, 3 in size, size * 2, type(size).__name__)
