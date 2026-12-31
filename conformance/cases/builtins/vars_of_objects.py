# behaviour: builtins.vars.gives-the-names-of-an-object
# known-failure: vars() and __dict__ give a view of the names that works like a dict but is a class of its own
# known-signature: the output matches, but the claimed symbol gives dict in CPython and object in Kipferl
# known-when: the program checks the type of that view, or uses a key that is not a string
class Point:
    kind = "point"

    def __init__(self):
        self.x = 1
        self.y = 2


def local(first):
    second = 2
    return vars()


point = Point()
print(vars(point), local(1), vars(Point)["kind"], "Point" in vars())
vars(point)["x"] = 5
print(point.x)
for value in (3, "text", None, []):
    try:
        print(vars(value))
    except TypeError as error:
        print(type(error).__name__, error)
try:
    print(vars(1, 2))
except TypeError as error:
    print(type(error).__name__, error)
