# behaviour: builtins.range.accepts-index-objects
import enum


class Level(enum.IntEnum):
    LOW = 1
    HIGH = 3


class Two:
    def __index__(self):
        return 2


print(list(range(Level.LOW, Level.HIGH)), list(range(Two())), list(range(0, 6, Two())))
