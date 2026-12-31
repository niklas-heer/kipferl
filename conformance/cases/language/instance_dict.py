# behaviour: syntax.Attribute.dict-of-an-instance-is-a-dict
# known-failure: vars() and __dict__ give a view of the names that works like a dict but is a class of its own
# known-signature: stdout line 1: expected 'dict True', got 'namedict True'
# known-about: syntax.Attribute, builtins.vars
# known-when: the program checks the type of that view, or uses a key that is not a string
class Point:
    def __init__(self):
        self.x = 1


point = Point()
names = point.__dict__
print(type(names).__name__, names == {"x": 1})
names["y"] = 2
print(point.y)
