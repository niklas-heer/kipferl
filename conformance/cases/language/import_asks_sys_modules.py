# behaviour: sys.modules.decides-what-an-import-gives
# file: real.py "print('real runs')\nWHERE = 'real'\n"
# file: pack/__init__.py "WHERE = 'pack'\n"
# file: pack/inner.py "WHERE = 'inner'\n"
# known-failure[built]: a built app needs every imported module when it is built, so kipferl build refuses one that only the program puts into sys.modules
# known-signature[built]: kipferl build failed: Error: Build failed: case.py:14: unsupported import 'missing'. Add a local missing/__init__.py or missing.py, use 'kipferl add <distribution>' for a compatible PyPI package, or u
# known-when[built]: the program puts its own object into sys.modules
import sys


class Fake:
    def __init__(self, where):
        self.WHERE = where


sys.modules["missing"] = Fake("fake missing")
import missing
from missing import WHERE

print(missing.WHERE, WHERE)
try:
    from missing import nothing
except ImportError as error:
    print(type(error).__name__, error, error.name)

sys.modules["real"] = Fake("fake real")
import real
from real import WHERE as where

print(real.WHERE, where)

import json as first

sys.modules["json"] = Fake("fake json")
import json
from json import WHERE as from_json

print(json.WHERE, from_json, first is json)
sys.modules["json"] = first
import json

print(json.dumps([1]), json is first)

import pack

sys.modules["pack.inner"] = Fake("fake inner")
import pack.inner as inner
from pack.inner import WHERE as from_inner

print(inner.WHERE, from_inner)

sys.modules["no.parent"] = Fake("fake child")
from no.parent import WHERE as from_child

print(from_child)
try:
    import no.parent
except ImportError as error:
    print(type(error).__name__, error, error.name)

sys.modules["pack"] = Fake("fake pack")
try:
    import pack.other
except ImportError as error:
    print(type(error).__name__, error, error.name)
