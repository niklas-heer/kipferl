# behaviour: runtime.imports.script-folder-is-first-in-sys-path
# modes: raw, run
# volatile: cwd
# file: beside.py "print(__name__, __file__)\n"
# file: sub/current.py "print(__name__, __file__)\n"
import os
import sys

print(sys.path[0])
os.chdir("sub")
import beside

try:
    import current
except ImportError as error:
    print(type(error).__name__, error)
sys.path.insert(0, ".")
import current
