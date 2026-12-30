# behaviour: collections.namedtuple.values-for-percent-format
import collections

Point = collections.namedtuple("Point", "x y")
print("%d x %d" % Point(1, 2))
print("%s" % (Point(1, 2),))
try:
    print("%s" % Point(1, 2))
except TypeError as error:
    print(error)
