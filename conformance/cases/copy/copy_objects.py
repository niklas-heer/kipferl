# behaviour: copy.copy.plain-objects
import copy


class Point:
    def __init__(self, x):
        self.x = x
        self.tags = []


point = Point(1)
twin = copy.copy(point)
twin.x = 2
print(point.x, twin.x, twin is point, twin.tags is point.tags)
print(type(twin).__name__)

group = {1}
other = copy.copy(group)
other.add(2)
print(sorted(group), sorted(other))
print(copy.copy(len) is len, copy.copy(Point) is Point)
