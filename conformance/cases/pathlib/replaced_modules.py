# behaviour: pathlib.Path.is_dir.uses-the-names-of-its-module
# behaviour: sys.modules.blocking-a-name-keeps-pathlib-working
import os
import pathlib
import sys

for name in ("stat", "errno", "fnmatch", "io"):
    sys.modules[name] = None
folder = pathlib.Path(".")
print(folder.is_dir(), folder.is_file(), pathlib.Path("missing").exists())
print([entry.is_dir() for entry in os.scandir("/") if entry.name == "usr"])
print(pathlib.PurePath("a/b.py").match("*.py"))

pathlib.S_ISDIR = lambda mode: False
print(folder.is_dir())
