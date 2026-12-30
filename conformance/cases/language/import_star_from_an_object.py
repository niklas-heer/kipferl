# behaviour: syntax.ImportFrom.takes-all-names-of-any-object
# behaviour: sys.modules.gives-names-to-a-star-import
import sys


class Listed:
    __all__ = ["first", "_second"]
    first = 1
    _second = 2
    third = 3


class Plain:
    def __init__(self):
        self.fourth = 4
        self._fifth = 5


sys.modules["listed"] = Listed
sys.modules["plain"] = Plain()
from listed import *
from plain import *

print(first, _second, fourth)
try:
    print(third)
except NameError as error:
    print(type(error).__name__, error)
try:
    print(_fifth)
except NameError as error:
    print(type(error).__name__, error)
