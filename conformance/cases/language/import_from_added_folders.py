# behaviour: runtime.imports.searches-added-folders-in-order
# modes: raw, run
# volatile: cwd
# file: one/both.py "WHERE = 'one'\n"
# file: two/both.py "WHERE = 'two'\n"
# file: one/last.py "WHERE = 'one'\n"
# file: two/pack/__init__.py "WHERE = 'two'\n"
# file: two/pack/inner.py "WHERE = 'two'\n"
# file: two/pack.py "WHERE = 'module'\n"
# file: more/extra.py "WHERE = 'more'\n"
# file: far/away.py "WHERE = 'far'\n"
import os
import sys


def show(module):
    print(module.__name__, module.WHERE, module.__file__)


try:
    import both
except ImportError as error:
    print(type(error).__name__, error)
sys.path.append("one")
sys.path.insert(0, os.path.abspath("two"))
import both
import last

show(both)
show(last)

import pack.inner

show(pack)
show(pack.inner)
print(pack.__path__)
try:
    import pack.extra
except ImportError as error:
    print(type(error).__name__, error)
pack.__path__.append(os.path.abspath("more"))
import pack.extra

show(pack.extra)

sys.path[:] = ["missing", None, b"far", 5, "case.py"]
try:
    import away
except ImportError as error:
    print(type(error).__name__, error)
sys.path = ("./far/",)
import away

show(away)
