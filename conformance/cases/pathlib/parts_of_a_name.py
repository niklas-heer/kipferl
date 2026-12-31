# behaviour: pathlib.Path.name.is-the-last-part
# behaviour: pathlib.Path.stem.drops-the-last-suffix
# behaviour: pathlib.Path.suffix.starts-at-the-last-dot
# behaviour: pathlib.Path.parent.goes-up-by-text
# behaviour: pathlib.Path.as_posix.writes-slashes
from pathlib import Path

for text in ("a/b.tar.gz", "/", ".", "", ".bashrc", "a/.config.d", "a/b/", "a.", "..", "../x", "/etc", "a//b/./c.txt", "no_suffix", " .x "):
    path = Path(text)
    print(repr(text), repr(path.name), repr(path.stem), repr(path.suffix), str(path.parent), str(path.parent.parent), path.as_posix())
