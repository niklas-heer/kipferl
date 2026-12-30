# behaviour: syntax.ClassDef.slots-refuse-other-attributes
# known-failure: __slots__ is ignored, so an attribute with another name is accepted
# known-about: syntax.ClassDef
# known-signature: stdout line 2: expected "AttributeError 'Point' object has no attribute 'z'", got 'accepted 4'
class Point:
    __slots__ = ("x", "y")

    def __init__(self, x, y):
        self.x = x
        self.y = y


point = Point(1, 2)
point.x = 3
print(point.x, point.y)
try:
    point.z = 4
    print("accepted", point.z)
except AttributeError as error:
    print(type(error).__name__, error)
