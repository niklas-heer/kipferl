# behaviour: runtime.imports.never-from-the-current-folder
# file: pack/__init__.py "KIND = 'package'\n"
# file: elsewhere/stray.py "print('stray.py ran')\n"
# file: elsewhere/pack/stray.py "print('pack/stray.py ran')\n"
# file: elsewhere/pack/other.py "print('pack/other.py ran')\n"
# file: elsewhere/folder/__init__.py "print('folder ran')\n"
import os

import pack

os.chdir("elsewhere")
try:
    import stray
except ImportError as error:
    print(type(error).__name__, error, error.name)
try:
    import folder.stray
except ImportError as error:
    print(type(error).__name__, error, error.name)
try:
    import pack.stray
except ImportError as error:
    print(type(error).__name__, error, error.name)
try:
    from pack import other
except ImportError as error:
    print(type(error).__name__, str(error).partition(" (")[0])
print(pack.KIND)
