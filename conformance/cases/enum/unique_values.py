# behaviour: enum.unique.refuses-aliases
from enum import CONTINUOUS, UNIQUE, Enum, IntEnum, unique, verify

for check in (unique, verify(UNIQUE)):
    try:

        @check
        class Color(Enum):
            RED = 1
            GREEN = 2
            CRIMSON = 1

    except ValueError as error:
        print(error)


@verify(UNIQUE, CONTINUOUS)
class Good(IntEnum):
    A = 1
    B = 2


print(list(unique(Good)))
try:

    @verify(CONTINUOUS)
    class Gap(IntEnum):
        A = 1
        D = 4

except ValueError as error:
    print(error)
