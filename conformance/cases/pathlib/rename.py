# behaviour: pathlib.Path.rename.returns-the-new-path
# file: a.txt "x"
from pathlib import Path

target = Path("a.txt").rename("b.txt")
print(repr(target), target.read_text(), Path("a.txt").exists())
