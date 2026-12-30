# behaviour: pathlib.Path.stat.reports-size-and-mode
# file: in.txt "hello"
from pathlib import Path

info = Path("in.txt").stat()
print(type(info).__name__, info.st_size, oct(info.st_mode))
try:
    Path("missing").stat()
except FileNotFoundError as error:
    print(type(error).__name__, error.args, str(error))
