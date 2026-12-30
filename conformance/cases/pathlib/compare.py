# behaviour: pathlib.PurePath.as_posix.returns-the-text
from pathlib import Path

print(Path("a//b") == Path("a/b"), Path("a") == "a", len({Path("a"), Path("./a"), Path("b")}), Path("a/b/").as_posix())
print(sorted([Path("b"), Path("a/c"), Path("a"), Path("a-b")]))
