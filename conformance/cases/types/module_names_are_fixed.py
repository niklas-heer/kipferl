# behaviour: types.ModuleType.keeps-its-dict
# volatile: traceback
# known-failure: another text says that the __dict__ of a module cannot be replaced
# known-signature: AttributeError: property '__dict__' of 'module' object has no setter
from types import ModuleType

ModuleType("a").__dict__ = {}
