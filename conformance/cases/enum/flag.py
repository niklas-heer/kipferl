# behaviour: enum.Flag.combines-members
from enum import Flag, auto


class Access(Flag):
    READ = auto()
    WRITE = auto()
    EXECUTE = auto()
    ALL = READ | WRITE | EXECUTE


both = Access.READ | Access.WRITE
print(both, repr(both), both.value, both.name, list(both), len(both), Access.READ in both, Access.EXECUTE in both)
print(list(Access), len(Access), Access.ALL, repr(Access(0)), bool(Access(0)), bool(both), Access(3) is both, Access(7) is Access.ALL)
print(~Access.READ, both & Access.READ, both ^ Access.WRITE, both == Access(3), Access.ALL & ~both, both & Access.EXECUTE, Access(0))
both |= Access.EXECUTE
print(both, [flag.name for flag in both], Access["ALL"], Access)
try:
    Access(8)
except ValueError as error:
    print(error)
try:
    Access.READ | 2
except TypeError as error:
    print(type(error).__name__)
