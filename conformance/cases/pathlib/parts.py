# behaviour: pathlib.PurePath.parts.splits-the-path
# behaviour: pathlib.PurePath.suffixes.lists-every-suffix
# behaviour: pathlib.PurePath.stem.drops-the-last-suffix
from pathlib import PurePosixPath

for text in ["", ".", "/", "a/b/c.tar.gz", "/usr/./lib//x", ".bashrc", "a.", "../x", "..x"]:
    path = PurePosixPath(text)
    print(repr(path), path.parts, repr(path.name), repr(path.suffix), path.suffixes, repr(path.stem), path.parent)
