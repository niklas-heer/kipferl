# behaviour: abc.ABC.isinstance-limits-nested-tuples
from abc import ABC


class Shape(ABC):
    pass


class Circle(Shape):
    pass


def nested(levels):
    classes = (int, Shape)
    for _ in range(levels):
        classes = (str, classes)
    return classes


print(isinstance(Circle(), nested(50)), issubclass(Circle, nested(50)))
print(isinstance("text", ((int, (Shape,)), bytes)))
deep = nested(200000)
for check, value in [(isinstance, Circle()), (issubclass, Circle)]:
    try:
        print(check(value, deep))
    except RecursionError as error:
        print(type(error).__name__)
