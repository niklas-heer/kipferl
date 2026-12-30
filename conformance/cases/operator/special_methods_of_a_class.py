# behaviour: operator.index.binds-the-method-of-the-class
# behaviour: operator.length_hint.binds-the-method-of-the-class
# behaviour: os.fspath.binds-the-method-of-the-class
import operator
import os


class Static:
    @staticmethod
    def __index__():
        return 4

    @staticmethod
    def __length_hint__():
        return 5

    @staticmethod
    def __fspath__():
        return "static"


class OfClass:
    @classmethod
    def __index__(cls):
        return len(cls.__name__)

    @classmethod
    def __length_hint__(cls):
        return len(cls.__name__)

    @classmethod
    def __fspath__(cls):
        return cls.__name__


class Computed:
    def __init__(self, number):
        self.number = number

    @property
    def __index__(self):
        return lambda: self.number

    @property
    def __length_hint__(self):
        return lambda: self.number

    @property
    def __fspath__(self):
        return lambda: str(self.number)


class Usual:
    def __index__(self):
        return 6

    def __length_hint__(self):
        return 7

    def __fspath__(self):
        return "usual"


for value in (Static(), OfClass(), Computed(8), Usual()):
    print(operator.index(value), operator.length_hint(value), os.fspath(value))


class Empty:
    pass


# Only the class counts, not the object.
empty = Empty()
empty.__index__ = empty.__length_hint__ = int
empty.__fspath__ = str
for action in (operator.index, os.fspath):
    try:
        action(empty)
    except TypeError as error:
        print(error)
print(operator.length_hint(empty, 9))


class Wrong:
    def __index__(self):
        return "a"

    def __length_hint__(self):
        return -1

    def __fspath__(self):
        return 5


for action in (operator.index, operator.length_hint, os.fspath):
    try:
        action(Wrong())
    except Exception as error:
        print(type(error).__name__, error)
