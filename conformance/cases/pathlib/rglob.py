# behaviour: pathlib.Path.rglob.finds-files-at-any-depth
# file: a.txt "1"
# file: sub/b.txt "22"
# file: sub/deep/c.txt "333"
# file: sub/deep/d.md "4444"
# known-failure: Path.rglob() does not exist
# known-signature: AttributeError: 'Path' object has no attribute 'rglob'
from pathlib import Path

print(sorted(str(path) for path in Path(".").rglob("*.txt")))
print(sorted(str(path) for path in Path("sub").rglob("*")))
print(list(Path("missing").rglob("*")))
