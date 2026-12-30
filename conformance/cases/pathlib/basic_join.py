# behaviour: pathlib.Path.joinpath.joins-relative-parts
from pathlib import Path

print(str(Path("a").joinpath("b", "c.txt")))
