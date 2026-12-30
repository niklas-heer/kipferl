# behaviour: typing.get_type_hints.functions-and-classes
import typing


class Shape:
    name: str
    parent: "Shape | None" = None


class Circle(Shape):
    radius: "float"


def scale(shape: Shape, factor: "int | float" = 1) -> None:
    pass


print(typing.get_type_hints(Shape))
print(typing.get_type_hints(Circle))
print(typing.get_type_hints(scale), scale(Circle()))
try:
    typing.get_type_hints(5)
except TypeError as error:
    print(type(error).__name__, error)
