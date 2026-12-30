# behaviour: pathlib.Path.unlink.honours-missing-ok
# file: a.txt ""
from pathlib import Path

path = Path("a.txt")
print(path.exists(), path.unlink(), path.exists(), path.unlink(missing_ok=True))
try:
    path.unlink()
except FileNotFoundError as error:
    print(error)
