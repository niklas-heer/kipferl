# behaviour: typing.Tuple.stands-in-annotations
# behaviour: typing.ClassVar.keeps-a-field-out-of-a-dataclass
# behaviour: typing.TypeVar.has-a-name
from dataclasses import dataclass, fields
from typing import ClassVar, Tuple, TypeVar

T = TypeVar("T")
Number = TypeVar("Number", int, float)


def pair(value: T, times: Number) -> Tuple[T, Number]:
    return value, times


@dataclass
class Item:
    count: ClassVar[int] = 5
    name: str = "x"
    size: Tuple[int, ...] = ()


print(pair("a", 2), T, T.__name__, Number.__name__)
print([field.name for field in fields(Item)], Item(), Item.count, Item("y", (1, 2)))
