# behaviour: dataclasses.dataclass.names-the-class-in-errors
# known-failure: errors about the arguments of a dataclass name an internal function instead of the class
# known-signature: stdout line 1: expected "TypeError Item.__init__() missing 1 required positional argument: 'size'", got "TypeError _create.<locals>.__init__() missing 1 required positional argument: 'size'"
# known-when: the program shows or compares the text of the error
from dataclasses import dataclass


@dataclass
class Item:
    size: int


for arguments in ((), (1, 2)):
    try:
        print(Item(*arguments))
    except TypeError as error:
        print(type(error).__name__, error)
