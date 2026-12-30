# behaviour: pathlib.PurePath.joinpath.restarts-at-absolute-parts
from pathlib import Path

base = Path("a")
print(base / "b" / "c", "x" / base, base / "/abs", base.joinpath("b", Path("c")), repr(base / "b"))
try:
    base / 1
except TypeError as error:
    print(type(error).__name__)
