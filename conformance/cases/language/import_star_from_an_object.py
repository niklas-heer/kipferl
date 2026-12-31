# behaviour: syntax.ImportFrom.takes-all-names-of-any-object
# behaviour: sys.modules.gives-names-to-a-star-import
# known-failure[built]: a built app needs every imported module when it is built, so kipferl build refuses one that only the program puts into sys.modules
# known-signature[built]: kipferl build failed: Error: Build failed: case.py:21: unsupported import 'listed'. Add a local listed/__init__.py or listed.py, use 'kipferl add <distribution>' for a compatible PyPI package, or use
# known-about[built]: sys.modules
# known-when[built]: the program puts its own object into sys.modules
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
