# behaviour: abc.ABC.refuses-classes-with-missing-methods
# behaviour: abc.abstractmethod.keeps-a-class-from-being-made
from abc import ABC, abstractmethod


class Shape(ABC):
    @abstractmethod
    def area(self):
        return 1

    @property
    @abstractmethod
    def name(self):
        return "shape"

    def show(self):
        return f"{self.name}: {self.area()}"


class Half(Shape):
    def area(self):
        return super().area() + len(super().name)


class Square(Half):
    name = "square"


print(Square().show(), sorted(Shape.__abstractmethods__), sorted(Half.__abstractmethods__), Square.__abstractmethods__)
for kind in (Shape, Half):
    try:
        kind()
    except TypeError as error:
        print(error)
print(Shape.area.__isabstractmethod__)
