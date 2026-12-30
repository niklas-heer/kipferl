# behaviour: builtins.super.init-subclass-passes-keywords-up
from abc import ABC, abstractmethod


class Plugin:
    names = []

    def __init_subclass__(cls, name=None, **rest):
        super().__init_subclass__(**rest)
        cls.names.append((cls.__name__, name))


class First(Plugin, name="one"):
    pass


class Second(First):
    def __init_subclass__(cls, **rest):
        super().__init_subclass__(**rest)
        cls.names.append("second " + cls.__name__)


class Third(Second, name="three"):
    pass


print(Plugin.names)


class Shape(ABC):
    def __init_subclass__(cls):
        super().__init_subclass__()
        print("shape", cls.__name__)

    @abstractmethod
    def area(self):
        return 0


class Square(Shape):
    def area(self):
        return super().area() + 4


print(Square().area())
try:

    class Wrong(Plugin, unknown=1):
        pass

except TypeError as error:
    print(type(error).__name__, error)
