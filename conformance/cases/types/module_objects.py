# behaviour: types.ModuleType.makes-a-module-that-no-list-has
# behaviour: types.ModuleType.keeps-attributes-like-a-loaded-module
# behaviour: builtins.dir.lists-the-names-of-a-made-module
# behaviour: sys.modules.takes-a-made-module
# file: helper.py "VALUE = 'file'\n"
# file: pack/__init__.py ""
# file: pack/part.py "VALUE = 'file'\n"
import sys
from types import ModuleType

module = ModuleType("helper", doc="text")
print(module, module.__dict__)
print(dir(module))
print("helper" in sys.modules, type(sys) is ModuleType, type(module) is ModuleType)
print(ModuleType(name="other").__dict__, ModuleType("a.b"), ModuleType("it's"))

module.VALUE = "made"
print(module.VALUE, sorted(module.__dict__))
module.__dict__["more"] = 5
print(module.more)
del module.more
try:
    print(module.more)
except AttributeError as error:
    print(type(error).__name__, error)
try:
    del module.more
except AttributeError as error:
    print(type(error).__name__, error)

import helper

print(helper.VALUE, helper is module)
sys.modules["helper"] = module
import helper
from helper import VALUE

print(helper is module, VALUE)
try:
    from helper import missing
except ImportError as error:
    print(type(error).__name__, error, error.name, error.path)


def lookup(name):
    return "looked up " + name


def refuse(name):
    raise AttributeError("no " + name)


module.__getattr__ = lookup
print(module.lazy)
module.__getattr__ = refuse
try:
    print(module.missing)
except AttributeError as error:
    print(type(error).__name__, error)
del module.__getattr__

part = ModuleType("pack.part")
part.VALUE = "made"
sys.modules["pack.part"] = part
import pack.part as found
from pack.part import VALUE

print(found is part, VALUE)
print(module == module, module == ModuleType("helper"), {module: 1}[module])

module.__name__ = "renamed"
print(module)
