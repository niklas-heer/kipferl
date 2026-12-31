# behaviour: importlib.reload.takes-an-instance-of-a-module-subclass
# behaviour: sys.modules.gives-a-module-subclass-to-reload
# file: part.py "VALUE = 1\n"
# known-failure: importlib.reload() refuses an object whose class extends types.ModuleType
# known-signature: TypeError: reload() argument must be a module
# known-about: importlib.reload
# known-when: a module object comes from your own subclass of types.ModuleType
import importlib
import sys
from types import ModuleType


class Lazy(ModuleType):
    pass


import part

lazy = Lazy("part")
sys.modules["part"] = lazy
print(type(importlib.reload(lazy)).__name__, lazy.VALUE)
