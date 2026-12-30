# behaviour: pathlib.PurePath.match.compares-from-the-right
from pathlib import PurePosixPath

for path, pattern in [("a/b.py", "*.py"), ("/a/b.py", "a/*.py"), ("/a/b.py", "/*.py"), ("a/b", "a/b/c"), ("A.PY", "*.py")]:
    print(path, pattern, PurePosixPath(path).match(pattern))
