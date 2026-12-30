# behaviour: pathlib.Path.mkdir.honours-parents-and-exist-ok
from pathlib import Path

Path("a/b/c").mkdir(parents=True)
Path("a/b").mkdir(exist_ok=True)
print(Path("a/b/c").is_dir())
try:
    Path("a").mkdir()
except FileExistsError as error:
    print(error)
try:
    Path("x/y").mkdir()
except FileNotFoundError as error:
    print(error)
