# behaviour: enum.auto.numbers-members-in-order
from enum import Enum, IntEnum, StrEnum, auto


class Step(Enum):
    FIRST = auto()
    SECOND = auto()
    TENTH = 10
    NEXT = auto()
    PAIR = (auto(), "x")


class Named(Enum):
    def _generate_next_value_(name, start, count, last_values):
        return f"{name}-{start}-{count}-{last_values}"

    ONE = auto()
    TWO = auto()


class Level(IntEnum):
    LOW = auto()
    HIGH = auto()


class Mode(StrEnum):
    READ_ONLY = auto()
    WRITE = "w"


print([step.value for step in Step], [name.value for name in Named], list(Level), list(Mode))
