# behaviour: sys.modules.loads-a-removed-module-again
# file: counter.py "print('counter runs')\nvalues = []\ndef get():\n    return values\nclass Thing:\n    pass\n"
# file: pack/__init__.py "print('pack runs')\n"
# file: pack/inner.py "print('inner runs')\n"
import sys

import counter

first = counter
get = counter.get
del sys.modules["counter"]
import counter

print(first is counter, sys.modules["counter"] is counter)
counter.values.append(1)
print(first.values, get(), counter.get(), get() is first.values)
print(first.Thing is counter.Thing, first.Thing.__module__)
print(sys.modules.pop("counter") is counter, "counter" in sys.modules)
from counter import values

print(values)

import pack.inner

old = pack
del sys.modules["pack.inner"]
from pack import inner

print(inner is old.inner, "pack.inner" in sys.modules)
import pack.inner

print(pack is old, pack.inner is inner, pack.inner is sys.modules["pack.inner"])
del sys.modules["pack"]
import pack.inner

print(pack is old, "pack" in sys.modules)

# The usual way to undo changes after a test
saved = dict(sys.modules)
sys.modules.clear()
sys.modules.update(saved)
import counter as again
import pack as again_pack

print(again is sys.modules["counter"], again_pack is pack)
