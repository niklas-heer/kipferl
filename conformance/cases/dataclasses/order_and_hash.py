# behaviour: dataclasses.dataclass.orders-and-hashes-instances
from dataclasses import dataclass, field


@dataclass(order=True)
class Version:
    major: int
    minor: int = 0
    note: str = field(default="", compare=False)


versions = [Version(2, 1, "c"), Version(1, 9, "b"), Version(1, 2, "a")]
print(sorted(versions), max(versions).note)
print(Version(1) < Version(2), Version(1) <= Version(1, 0, "x"), Version(1) > Version(2), Version(1) >= Version(1))
print(Version(1, 0, "x") == Version(1, 0, "y"))
try:
    Version(1) < 3
except TypeError as error:
    print(type(error).__name__)


@dataclass(frozen=True)
class Key:
    name: str
    size: int = 0


table = {Key("a"): 1, Key("a", 1): 2}
print(table[Key("a")], table[Key("a", 1)], Key("b") in table, hash(Key("a")) == hash(Key("a", 0)))


@dataclass(unsafe_hash=True)
class Loose:
    name: str
    extra: list = field(default_factory=list, hash=False)


print(len({Loose("a"), Loose("a", []), Loose("b")}))
try:

    @dataclass(order=True, eq=False)
    class Wrong:
        x: int = 0

except ValueError as error:
    print(error)
