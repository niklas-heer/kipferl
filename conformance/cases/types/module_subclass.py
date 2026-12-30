# behaviour: types.ModuleType.can-be-a-base-class
# behaviour: builtins.dir.lists-the-names-of-a-module-with-a-class
# behaviour: sys.modules.takes-a-module-with-a-class
# file: helper.py "VALUE = 'file'\n"
import sys
from types import ModuleType


class Lazy(ModuleType):
    kind = "lazy"

    def __init__(self, name, value):
        super().__init__(name, "text")
        self.value = value

    def __getattr__(self, name):
        return self.value * 2

    @property
    def triple(self):
        return self.value * 3


module = Lazy("helper", 7)
print(module.__name__, module.__doc__, module.kind, module.value, module.late, module.triple)
print(isinstance(module, ModuleType), type(module).__name__, sorted(module.__dict__))
print(dir(module))
sys.modules["helper"] = module
import helper

print(helper is module, helper.triple)


class Plain(ModuleType):
    pass


plain = Plain("plain")
print(plain)
try:
    print(plain.missing)
except AttributeError as error:
    print(type(error).__name__, error)
sys.modules["helper"] = plain
try:
    from helper import missing
except ImportError as error:
    print(type(error).__name__, error)
plain.__getattr__ = lambda name: 5
print(plain.missing)
