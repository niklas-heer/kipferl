# behaviour: enum.Enum.descriptors-and-setattr-in-the-class
from enum import Enum


class Limit:
    def __get__(self, owner, owner_type=None):
        return "limit of " + ("the class" if owner is None else owner.name)


class Color(Enum):
    RED = 1
    BLUE = 2
    limit = Limit()

    def __setattr__(self, name, value):
        object.__setattr__(self, name, value)

    @property
    def double(self):
        return self.value * 2


print(list(Color), Color.RED.double, Color.limit, Color.BLUE.limit, Color(2).name)
Color.RED.note = "warm"
print(Color.RED.note)
