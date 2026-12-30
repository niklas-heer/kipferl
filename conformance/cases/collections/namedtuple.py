# behaviour: collections.namedtuple.gives-fields-names-and-defaults
from collections import namedtuple

Point = namedtuple("Point", ["x", "y"])
point = Point(1, y=2)
print(point, point.x, point[1], point._fields, Point._fields, len(point), list(point))
x, y = point
print(x, y, point == (1, 2), point == Point(1, 2), point < Point(1, 3), hash(point) == hash((1, 2)))
print(point._replace(y=5), point._asdict(), Point._make([7, 8]), {point: "p"}[Point(1, 2)])
Row = namedtuple("Row", "name size kind", defaults=("file",))
print(Row("a", 3), Row("b", 4, "dir"), Row._field_defaults, sorted([Row("b", 1), Row("a", 2)]))
print(namedtuple("Odd", "ok def ok _x", rename=True)._fields, namedtuple("Odd", "a, b")._fields)
print("{0.x}-{0.y}".format(point), max(point), sum(point))
for action in (lambda: Point(1), lambda: Point(1, 2, 3), lambda: setattr(point, "x", 9)):
    try:
        action()
    except (TypeError, AttributeError) as error:
        print(type(error).__name__)
for names in ("a a", "def", "_a", "1a"):
    try:
        namedtuple("Bad", names)
    except ValueError as error:
        print(error)
try:
    point._replace(z=1)
except ValueError as error:
    print(error)
