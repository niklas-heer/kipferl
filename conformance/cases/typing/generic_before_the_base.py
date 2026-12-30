# behaviour: typing.Generic.can-stand-before-the-real-base-class
from typing import Generic, Protocol, TypeVar

T = TypeVar("T")


class Greeter:
    def greet(self):
        return "hello from " + type(self).__name__


class First(Generic[T], Greeter):
    pass


class Last(Greeter, Generic[T], object):
    pass


class Shape(Protocol, Generic[T]):
    pass


print(First().greet(), First[int]().greet(), isinstance(First(), Greeter))
print(Last().greet(), Last[int]().greet(), isinstance(Last(), Greeter))
print(Shape.__name__, issubclass(First, Last))
try:

    class Wrong(object, Greeter):
        pass

except TypeError as error:
    print(type(error).__name__, error)
try:

    class Twice(Greeter, Greeter):
        pass

except TypeError as error:
    print(type(error).__name__, error)
