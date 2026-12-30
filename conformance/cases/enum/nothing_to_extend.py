# behaviour: enum.Enum.cannot-extend-a-class-with-members
from enum import Enum, member, nonmember


class Color(Enum):
    RED = 1


try:

    class More(Color):
        BLUE = 2

except TypeError as error:
    print(error)


class Base(Enum):
    def shout(self):
        return self.name + "!"


class Tone(Base):
    _ignore_ = "helper"
    helper = 5
    LOW = 1
    TWICE = nonmember(2)

    @member
    def ACTION():
        return "ran"


print(Tone.LOW.shout(), Tone.TWICE, list(Tone.__members__), Tone.ACTION.value())
