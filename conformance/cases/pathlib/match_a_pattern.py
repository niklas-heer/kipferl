# behaviour: pathlib.Path.match.compares-from-the-right
from pathlib import Path

for text, pattern in (("a/b.py", "*.py"), ("a/b.py", "b.*"), ("a/b.py", "a/*.py"), ("/a/b.py", "/*.py"), ("/a/b.py", "/a/*"), ("a/b/c.py", "a/*.py"), ("a/b.PY", "*.py"), ("a", "a/b"), ("a/b", "?"), ("a/x1", "x[0-9]"), ("a/b/c", "**/c")):
    print(text, pattern, Path(text).match(pattern))
try:
    Path("a").match("")
except ValueError as error:
    print(error)
