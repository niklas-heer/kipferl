# behaviour: syntax.Attribute.dict-of-an-instance-iterates-over-names
class Point:
    kind = "point"

    def __init__(self):
        self.x = 1
        self.y = 2


point = Point()
names = point.__dict__
print(len(names), bool(names), list(names), sorted(names, reverse=True))
print(list(names.keys()), list(names.values()), list(reversed(names)))
print(dict(names), {**names}, [key.upper() for key in names])
print("kind" in list(Point.__dict__))

iterator = iter(names)
print(next(iterator), list(iterator), next(iterator, "end"))
for key in names:
    print(key, names[key])
names.clear()
print(len(names), bool(names), list(names))

point.x = 1
try:
    for key in point.__dict__:
        setattr(point, "added", 1)
except RuntimeError as error:
    print(error)
