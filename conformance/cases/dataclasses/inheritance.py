# behaviour: dataclasses.dataclass.inherits-fields
from dataclasses import dataclass, field, fields


@dataclass
class Base:
    x: int = 1
    y: int = 2


@dataclass
class Child(Base):
    z: int = 3
    x: int = 10


@dataclass
class Plain(Child):
    pass


print(Child(), Child(1, 2, 3), Plain(5), [f.name for f in fields(Child)])
print(Child() == Child(), Child() == Plain(), isinstance(Child(), Base))


class Undecorated(Base):
    extra: int = 9


print(Undecorated(4), Undecorated(4).extra, Undecorated(4) == Base(4))


@dataclass
class Chain(Base):
    items: list = field(default_factory=list)

    def __post_init__(self):
        self.items.append(self.x)


print(Chain(), Chain(7, items=[0]))
