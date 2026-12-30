# behaviour: pathlib.PurePath.with_name.changes-the-last-part
# behaviour: pathlib.PurePath.with_suffix.changes-the-suffix
# behaviour: pathlib.PurePath.with_stem.changes-the-stem
from pathlib import PurePosixPath

path = PurePosixPath("d/file.tar.gz")
print(path.with_name("x"), path.with_suffix(".py"), path.with_suffix(""), path.with_stem("s"))
try:
    path.with_suffix("py")
except ValueError as error:
    print(error)
try:
    PurePosixPath("/").with_name("x")
except ValueError as error:
    print(error)
