# behaviour: dataclasses.dataclass.names-the-class-in-errors
from dataclasses import dataclass


@dataclass
class Item:
    size: int


for arguments in ((), (1, 2)):
    try:
        print(Item(*arguments))
    except TypeError as error:
        print(type(error).__name__, error)
