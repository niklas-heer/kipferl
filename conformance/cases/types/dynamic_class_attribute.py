# behaviour: types.DynamicClassAttribute.works-only-for-instances
from types import DynamicClassAttribute


class Box:
    def __init__(self):
        self.stored = 1

    @DynamicClassAttribute
    def size(self):
        "The size."
        return self.stored

    @size.setter
    def size(self, value):
        self.stored = value

    @DynamicClassAttribute
    def fixed(self):
        return "fixed"


box = Box()
box.size += 4
print(box.size, box.fixed, type(Box.__dict__["size"]).__name__, Box.__dict__["size"].__doc__)
for action in (lambda: Box.size, lambda: setattr(box, "fixed", 1), lambda: delattr(box, "size")):
    try:
        action()
    except AttributeError as error:
        print(type(error).__name__, error)
