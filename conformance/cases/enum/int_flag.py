# behaviour: enum.IntFlag.mixes-with-numbers
from enum import IntFlag


class Mode(IntFlag):
    READ = 4
    WRITE = 2
    RUN = 1


both = Mode.READ | Mode.WRITE
print(both, repr(both), both + 1, both == 6, both | 1, repr(both | 8), repr(Mode(0)), Mode.READ & 6, list(Mode), list(both), f"{both:03b}")
print(repr(~Mode.READ), int.bit_count(both.value), both & Mode.RUN == 0, isinstance(both, int), Mode.RUN in both, max(Mode))
