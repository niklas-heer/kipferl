# behaviour: typing.TypedDict.collects-the-keys-of-all-its-bases
from typing import Generic, TypedDict, TypeVar

T = TypeVar("T")


class Point(TypedDict):
    x: int
    y: int


class Named(TypedDict, total=False):
    name: str


class Place(Point, Named, total=False):
    city: str


class Spot(Place, total=True):
    x: int
    open: bool


class Box(TypedDict, Generic[T]):
    content: T


for kind in (Point, Named, Place, Spot, Box):
    print(kind.__name__, list(kind.__annotations__))
print(Place(x=1, y=2, name="a", city="b"), Box(content=3))
Point.__annotations__ = {"z": int}
print(Point.__annotations__, list(Place.__annotations__))
