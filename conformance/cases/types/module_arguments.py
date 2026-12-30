# behaviour: types.ModuleType.refuses-wrong-arguments
from types import ModuleType


def attempt(function):
    try:
        print(function())
    except TypeError as error:
        print(type(error).__name__, error)


attempt(lambda: ModuleType())
attempt(lambda: ModuleType(doc="text"))
attempt(lambda: ModuleType(5))
attempt(lambda: ModuleType(None))
attempt(lambda: ModuleType("a", "b", "c"))
attempt(lambda: ModuleType("a", name="b"))
attempt(lambda: ModuleType("a", other=1))
attempt(lambda: ModuleType("a", doc=5).__doc__)
attempt(lambda: ModuleType.__new__(ModuleType).__dict__)

module = ModuleType("first")
module.value = 1
module.__init__("second", "text")
print(module, module.__doc__, module.value)
