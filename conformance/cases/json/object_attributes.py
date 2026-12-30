# behaviour: json.dumps.writes-the-attributes-of-an-object
import json


class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y


shape = {"name": "line", "points": [Point(1, 2), Point(None, [Point("a", {})])]}
print(json.dumps(Point(1, 2).__dict__), json.dumps(Point("b", "a").__dict__, sort_keys=True, indent=1))
print(json.dumps(shape, default=lambda value: value.__dict__, indent=2))
print("".join(json.JSONEncoder(default=lambda value: value.__dict__).iterencode(shape)))
point = Point(1, 2)
point.x = point
try:
    json.dumps(point, default=lambda value: value.__dict__)
except ValueError as error:
    print(type(error).__name__, error)
