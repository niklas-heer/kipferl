# behaviour: pathlib.Path.is-a-pure-path
# behaviour: pathlib.PurePosixPath.is-the-class-of-paths
import os
import pathlib

for path in (pathlib.Path("a"), pathlib.PurePath("a"), pathlib.PosixPath("a"), pathlib.PurePosixPath("a")):
    print(type(path).__name__, isinstance(path, pathlib.Path), isinstance(path, pathlib.PurePath), isinstance(path, pathlib.PosixPath),
          isinstance(path, pathlib.PurePosixPath), isinstance(path, pathlib.PureWindowsPath), isinstance(path, os.PathLike))
print(issubclass(pathlib.Path, pathlib.PurePosixPath), issubclass(pathlib.PosixPath, pathlib.PurePosixPath))
