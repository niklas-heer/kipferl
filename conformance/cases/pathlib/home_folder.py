# behaviour: pathlib.Path.home.reads-the-environment
# behaviour: os.Environ.get.gives-a-default-for-a-missing-name
# behaviour: os.Environ.items.lists-names-and-values
# env: TOOL_LEVEL=5
# env: TOOL_EMPTY=
import os
from pathlib import Path

os.environ["HOME"] = "/home/somebody"
print(Path.home(), Path("~/notes").expanduser(), type(Path.home()) is type(Path("x")))
print(os.environ.get("TOOL_LEVEL"), os.environ.get("TOOL_MISSING"), os.environ.get("TOOL_MISSING", "none"), repr(os.environ.get("TOOL_EMPTY", "none")))
os.environ["TOOL_NEW"] = "a=b"
print(sorted((name, value) for name, value in os.environ.items() if name.startswith("TOOL_")))
del os.environ["TOOL_NEW"]
print(os.environ.get("TOOL_NEW"), len([name for name, value in os.environ.items() if name == "TOOL_LEVEL"]))
try:
    os.environ.get(5)
except TypeError as error:
    print(error)
