# behaviour: pathlib.Path.write_text.returns-the-number-of-characters
# behaviour: pathlib.Path.write_bytes.returns-the-number-of-bytes
from pathlib import Path

path = Path("out.txt")
print(path.write_text("grün\n", encoding="utf-8"), path.stat().st_size, len(path.read_bytes()))
print(path.write_bytes(b"ab"), path.read_text())
try:
    path.write_text(b"x")
except TypeError as error:
    print(error, path.read_text())
