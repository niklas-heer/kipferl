# behaviour: os.path.basename.accepts-a-path-object
import os.path
from pathlib import Path

print(repr(os.path.basename(Path("a/b"))), repr(os.path.basename(Path("a/b/"))), repr(os.path.basename("a/b/")))
