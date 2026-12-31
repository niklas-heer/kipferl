# behaviour: enum.Enum.members-cannot-be-replaced
# known-failure: a member can be replaced or deleted through the class, because the class of an enum has no __setattr__ and __delattr__ of its own
# known-signature: stdout line 1: expected "AttributeError cannot reassign member 'RED'", got 'replaced'
# known-when: the program replaces or deletes a member of the enum
from enum import Enum


class Color(Enum):
    RED = 1


try:
    Color.RED = 2
    print("replaced")
except AttributeError as error:
    print(type(error).__name__, error)
print(Color.RED, Color(1))
