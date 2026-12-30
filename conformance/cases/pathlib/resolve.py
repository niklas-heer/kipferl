# behaviour: pathlib.Path.resolve.follows-links
# file: real/a.txt ""
from pathlib import Path

Path("link").symlink_to("real")
here = Path.cwd().resolve()
print(Path("link/../real/a.txt").resolve().relative_to(here), Path("link").resolve().relative_to(here))
print(Path("missing/x/..").resolve().relative_to(here), Path("a").absolute().is_absolute())
try:
    Path("missing").resolve(strict=True)
except FileNotFoundError as error:
    print(error.errno)
