# behaviour: runtime.imports.empty-entry-is-the-current-folder
# modes: raw
# volatile: cwd
# file: sub/current.py "print(__name__, __file__)\n"
import os
import sys

sys.path[0] = ""
os.chdir("sub")
import current
