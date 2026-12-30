# behaviour: pathlib.Path.read_text.returns-decoded-content
# file: in.txt "gr\u00fc\u00dfe\n"
# file: empty.txt ""
# known-failure: str.encode() takes no encoding argument
# known-signature: TypeError: expected 1 arguments, got 2
from pathlib import Path

print(Path("in.txt").read_text(encoding="utf-8").encode("utf-8"), repr(Path("empty.txt").read_text()))
try:
    Path("missing.txt").read_text()
except FileNotFoundError as error:
    print(type(error).__name__, error.args, error.filename)
