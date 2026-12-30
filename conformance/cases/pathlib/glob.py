# behaviour: pathlib.Path.glob.matches-patterns
# file: a.py ""
# file: .hidden.py ""
# file: pkg/b.py ""
# file: pkg/sub/c.py ""
# file: pkg/sub/d.txt ""
from pathlib import Path

for pattern in ["*.py", "*/*.py", "**/*.py", "pkg/**", "**/sub/*", "[ab].py", "missing/*"]:
    print(pattern, sorted(str(path) for path in Path(".").glob(pattern)))
try:
    list(Path(".").glob("/abs"))
except NotImplementedError as error:
    print(type(error).__name__, error)
