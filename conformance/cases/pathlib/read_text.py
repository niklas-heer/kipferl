# behaviour: pathlib.Path.read_text.returns-decoded-content
# file: in.txt "gr\u00fc\u00dfe\n"
# file: empty.txt ""
# known-failure: Path.read_text() does not exist
# known-signature: AttributeError: 'Path' object has no attribute 'read_text'
from pathlib import Path

print(Path("in.txt").read_text(encoding="utf-8").encode("utf-8"), repr(Path("empty.txt").read_text()))
try:
    Path("missing.txt").read_text()
except FileNotFoundError as error:
    print(type(error).__name__, error.args, error.filename)
