# behaviour: functools.wraps.call-errors-name-the-wrapped-function
# behaviour: dataclasses.dataclass.call-errors-name-the-class
# An error for a wrong call names the function by its `__qualname__`, also when the program assigned it.
import dataclasses
import functools


def show(call):
    try:
        print("no error:", call())
    except TypeError as error:
        print(error)


def logged(function):
    @functools.wraps(function)
    def wrapper(name, *, times=1):
        return function(name) * times

    return wrapper


@logged
def greet(name):
    return "hello " + name


class Greeter:
    @logged
    def greet(self):
        return "hello"


print(greet("Ada", times=2), Greeter().greet())
show(lambda: greet())
show(lambda: greet("Ada", "Bob"))
show(lambda: greet("Ada", tims=2))
show(lambda: greet("Ada", name="Bob"))
show(lambda: greet(*1))
show(lambda: greet(**{"name": "Ada"}, **{"name": "Bob"}))
show(lambda: Greeter().greet(1))


@dataclasses.dataclass
class Point:
    x: int
    y: int = 0

    @dataclasses.dataclass
    class Unit:
        name: str


show(lambda: Point())
show(lambda: Point(1, 2, 3))
show(lambda: Point(1, z=3))
show(lambda: Point(1, x=3))
show(lambda: Point.Unit())


# Functions made from one `def` keep their own names.
def make():
    def inner(value):
        return value

    return inner


first, second = make(), make()
first.__qualname__ = "first of two, 100%s"
first.__name__ = "not used in the error"
print(first(1), second(2))
show(lambda: first())
show(lambda: second())


def numbers(end):
    yield from range(end)


numbers.__qualname__ = "count"
print(list(numbers(2)))
show(lambda: numbers())
