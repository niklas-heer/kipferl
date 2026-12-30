# behaviour: abc.ABC.register-makes-virtual-subclasses
from abc import ABC


class Plugin(ABC):
    name = "plugin"


class Ready(ABC):
    @classmethod
    def __subclasshook__(cls, other):
        return other.__name__ == "Child"


@Plugin.register
class Foreign:
    ready = True


class Child(Foreign):
    pass


print(isinstance(Foreign(), Plugin), issubclass(Child, Plugin), isinstance(3, Plugin), isinstance(Child(), Ready))
Plugin.register(int)
print(isinstance(3, Plugin), isinstance("3", Plugin), isinstance("3", Ready), Foreign.__name__)
