# behaviour: typing.cast.returns-the-value
# behaviour: typing.final.marks-the-object
# behaviour: typing.no_type_check.hides-the-hints
# behaviour: typing.overload.gives-a-function-that-cannot-be-called
import typing

value = []
print(typing.cast(typ=int, val=value) is value, typing.cast("list[int]", value) is value)


def work(count: int) -> str:
    return "done"


print(typing.final(f=work) is work, work.__final__, typing.final(5))
print(typing.get_type_hints(work))
print(typing.no_type_check(arg=work) is work, typing.get_type_hints(work), work(1))


@typing.final
class Shape:
    side: int

    def area(self, scale: int): ...

    @classmethod
    def make(cls, side: int): ...

    class Inner:
        def deep(self, value: int): ...


print(Shape.__final__, typing.get_type_hints(Shape), typing.get_type_hints(Shape.area))
typing.no_type_check(Shape)
print(Shape().area(1), Shape.make(1), Shape.Inner().deep(1))
for item in Shape, Shape.area, Shape.make, Shape.Inner, Shape.Inner.deep:
    print(typing.get_type_hints(item))

for stub in typing.overload(func=work), typing.overload(work):
    try:
        stub(1, key=2)
    except NotImplementedError as error:
        print(stub is work, type(error).__name__, error)
for function in typing.cast, typing.final, typing.overload, typing.no_type_check:
    try:
        function()
    except TypeError as error:
        print(error)
