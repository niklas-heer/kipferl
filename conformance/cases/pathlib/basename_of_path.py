# behaviour: os.path.basename.accepts-a-path-object
# known-failure: os.path functions reject path objects
# known-signature: AttributeError: 'Path' object has no attribute '__len__'
import os.path
from pathlib import Path

print(repr(os.path.basename(Path("a/b"))), repr(os.path.basename(Path("a/b/"))), repr(os.path.basename("a/b/")))
