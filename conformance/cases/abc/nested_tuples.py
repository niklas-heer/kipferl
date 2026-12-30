# behaviour: abc.ABC.register-counts-in-nested-tuples
from abc import ABC


class Shape(ABC):
    pass


class Circle:
    pass


Shape.register(Circle)


def nested(levels):
    classes = (bytes, Shape)
    for _ in range(levels):
        classes = (str, classes)
    return classes


print(isinstance(Circle(), nested(50)), isinstance(3, nested(50)))
print(issubclass(Circle, nested(50)), issubclass(int, nested(50)))
deep = nested(200000)
try:
    print(isinstance(Circle(), deep))
except RecursionError as error:
    print(type(error).__name__)
try:
    print(issubclass(Circle, deep))
except RecursionError as error:
    print(type(error).__name__)
