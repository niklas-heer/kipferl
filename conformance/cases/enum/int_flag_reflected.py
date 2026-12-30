# behaviour: enum.IntFlag.combines-with-a-number-on-the-left
from enum import IntFlag


class Mode(IntFlag):
    READ = 4
    WRITE = 2


print(repr(6 & Mode.WRITE), repr(1 | Mode.READ), repr(6 ^ Mode.READ))
