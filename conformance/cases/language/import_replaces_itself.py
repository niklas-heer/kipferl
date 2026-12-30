# behaviour: sys.modules.lets-a-module-replace-itself
# file: swapped.py "import sys\nclass Value:\n    x = 1\nsys.modules[__name__] = Value()\n"
# file: gone.py "import sys\nprint('gone runs')\ndel sys.modules[__name__]\n"
# file: nothing.py "import sys\nsys.modules[__name__] = None\n"
# file: fails.py "import sys\nprint('fails runs')\nsys.modules['side'] = 5\nraise ValueError('no')\n"
import sys

import swapped
from swapped import x

print(type(swapped).__name__, x, swapped is sys.modules["swapped"])


def show(name, error):
    print(name, type(error).__name__, error, name in sys.modules)


try:
    import gone
except KeyError as error:
    show("gone", error)
try:
    import gone
except KeyError as error:
    show("gone", error)
try:
    import fails
except ValueError as error:
    show("fails", error)
try:
    import fails
except ValueError as error:
    show("fails", error)
print(sys.modules["side"])
import nothing

print(nothing)
try:
    import nothing
except ImportError as error:
    print(type(error).__name__, error)
