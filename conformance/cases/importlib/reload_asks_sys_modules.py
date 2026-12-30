# behaviour: importlib.reload.needs-the-module-in-sys-modules
# behaviour: sys.modules.decides-what-reload-gives
# file: plain.py "print('plain runs')\n"
# file: pack/__init__.py ""
# file: pack/inner.py "print('inner runs')\n"
# file: changes.py "import sys\nsys.modules[__name__] = sys.modules.pop('next')\n"
import importlib
import sys

import pack.inner
import plain


def attempt(module):
    try:
        print(importlib.reload(module) is module)
    except ImportError as error:
        print(type(error).__name__, error, error.name)


attempt(plain)
sys.modules["plain"] = 5
attempt(plain)
del sys.modules["plain"]
attempt(plain)
attempt(pack.inner)
package = sys.modules.pop("pack")
attempt(package.inner)
sys.modules["pack"] = package
attempt(package.inner)

# A module can replace itself, also while it is reloaded.
sys.modules["next"] = 5
import changes

print(changes)
