# behaviour: dataclasses.dataclass.rejects-wrong-definitions
from dataclasses import dataclass, field

try:

    @dataclass
    class Late:
        x: int = 1
        y: int

except TypeError as error:
    print(error)
try:

    @dataclass
    class Mutable:
        x: list = []

except ValueError as error:
    print(error)
try:

    @dataclass
    class Untyped:
        x = field(default=1)

except TypeError as error:
    print(error)


@dataclass(frozen=True)
class Frozen:
    x: int = 1


try:

    @dataclass
    class Thawed(Frozen):
        y: int = 1

except TypeError as error:
    print(error)
