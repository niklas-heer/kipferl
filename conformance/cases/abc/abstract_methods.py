# behaviour: abc.ABC.refuses-classes-with-missing-methods
from abc import ABC, abstractmethod


class Shape(ABC):
    def __init__(self, name):
        self.name = name

    @abstractmethod
    def area(self):
        return "unknown"

    @property
    @abstractmethod
    def sides(self):
        return 0

    def describe(self):
        return f"{self.name}: {self.area()}"


class Square(Shape):
    def __init__(self, size):
        super().__init__("square")
        self.size = size

    def area(self):
        return super().area() + str(self.size**2)

    @property
    def sides(self):
        return super().sides + 4


class Partial(Shape):
    label = "partial"


print(Square(3).describe(), Square(3).sides, isinstance(Square(1), Shape), issubclass(Square, ABC))
for kind in (Shape, Partial):
    try:
        kind("x")
    except TypeError as error:
        print(error)
