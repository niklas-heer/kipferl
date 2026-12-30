# behaviour: json.dumps.calls-default-for-unknown-objects
# behaviour: json.dumps.detects-circular-references
import json


class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y


def convert(value):
    if isinstance(value, Point):
        return {"x": value.x, "y": value.y}
    if isinstance(value, set):
        return sorted(value)
    raise TypeError(f"cannot write {type(value).__name__}")


print(json.dumps([Point(1, 2), {3, 1, 2}], default=convert))
print(json.dumps({"p": Point(Point(1, 2), [])}, default=convert, indent=1))
print(json.dumps(Point(1, 2), default=lambda value: "point"))
for value, default in ((Point(1, 2), None), (b"x", None), ([{1}], None), (1j, convert)):
    try:
        json.dumps(value, default=default)
    except TypeError as error:
        print(error)
circle = [1]
circle.append(circle)
mapping = {}
mapping["self"] = {"again": mapping}
for value in (circle, mapping):
    try:
        json.dumps(value)
    except ValueError as error:
        print(error)
try:
    json.dumps(Point(1, 2), default=lambda value: value)
except ValueError as error:
    print(error)
shared = [1]
print(json.dumps([shared, shared]))
