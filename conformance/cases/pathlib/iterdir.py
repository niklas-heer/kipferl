# behaviour: pathlib.Path.iterdir.yields-children
# file: top/a.txt ""
# file: top/sub/b.txt ""
from pathlib import Path

print(sorted(Path("top").iterdir()), sorted(path.name for path in Path("top").iterdir() if path.is_file()))
try:
    list(Path("missing").iterdir())
except FileNotFoundError as error:
    print(error)
