# behaviour: builtins.range.accepts-index-objects
# known-failure: range() accepts only int, not objects with __index__ such as members of IntEnum
# known-signature: TypeError: expected 'int', got 'Level'
import enum


class Level(enum.IntEnum):
    LOW = 1
    HIGH = 3


class Two:
    def __index__(self):
        return 2


print(list(range(Level.LOW, Level.HIGH)), list(range(Two())), list(range(0, 6, Two())))
