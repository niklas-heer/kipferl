# behaviour: sys.modules.stops-an-import-with-none
# behaviour: sys.modules.can-hold-any-object
# file: real.py "print('real runs')\n"
# known-failure[built]: a built app needs every imported module when it is built, so kipferl build refuses one that only the program puts into sys.modules
# known-signature[built]: kipferl build failed: Error: Build failed: case.py:27: unsupported import 'number'. Add a local number/__init__.py or number.py, use 'kipferl add <distribution>' for a compatible PyPI package, or use
# known-about[built]: sys.modules
# known-when[built]: the program puts its own object into sys.modules
import sys

sys.modules["real"] = None
try:
    import real
except ImportError as error:
    print(type(error).__name__, error, error.name)
sys.modules["json"] = None
try:
    from json import dumps
except ImportError as error:
    print(type(error).__name__, error, error.name)
sys.modules["package"] = None
try:
    import package.inner
except ImportError as error:
    print(type(error).__name__, error, error.name)
del sys.modules["real"]
import real

print(real.__name__)

sys.modules["number"] = 5
import number
from number import real as part

print(number, part)
try:
    from number import absent
except ImportError as error:
    print(type(error).__name__, error, error.name, error.path)
sys.modules["text"] = "text"
import text

print(text)
