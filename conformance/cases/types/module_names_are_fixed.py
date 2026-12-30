# behaviour: types.ModuleType.keeps-its-dict
# known-failure: another text says that the __dict__ of a module cannot be replaced
# known-signature: stdout line 1: expected 'AttributeError readonly attribute', got "AttributeError property '__dict__' of 'module' object has no setter"
from types import ModuleType

try:
    ModuleType("a").__dict__ = {}
except AttributeError as error:
    print(type(error).__name__, error)
