# behaviour: os.fspath.accepts-path-like-objects
import os
from pathlib import Path


class Location:
    def __fspath__(self):
        return "made"


os.mkdir(Location())
print(os.fspath(Location()), os.path.join(Path("a"), "b"), os.path.exists(Location()), sorted(os.listdir(Path("."))))
try:
    os.fspath(1)
except TypeError as error:
    print(error)
