# behaviour: syntax.NotEq.inverts-the-eq-of-the-class
from dataclasses import dataclass


@dataclass
class Point:
    x: int


class Same:
    def __eq__(self, other):
        return True


class Unsure:
    def __eq__(self, other):
        return NotImplemented


class Plain:
    pass


class Late:
    pass


Late.__eq__ = lambda self, other: True
print(Point(1) != Point(1), Point(1) != Point(2), Point(1) != 1, Point(1) == Point(1))
print(Same() != 1, 1 != Same(), Same() != Same(), Same() != None, None != Same())
print(Late() != Late(), Late() != 1, 1 != Late())
unsure = Unsure()
print(unsure != unsure, unsure != Unsure(), unsure != 1, unsure == unsure)
plain = Plain()
print(plain == Same(), plain != Same(), Same() == plain, None == Same())
print(plain != plain, plain != Plain(), plain == Plain())
print(plain.__eq__(Plain()), plain.__eq__(plain), plain.__ne__(plain), plain.__ne__(1))
