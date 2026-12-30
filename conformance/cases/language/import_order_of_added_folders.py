# behaviour: runtime.imports.added-folder-wins-by-its-position
# modes: raw, run
# file: config.py "WHERE = 'own'\n"
# file: late.py "WHERE = 'own'\n"
# file: other/__init__.py "WHERE = 'own'\n"
# file: other/inner.py "WHERE = 'own'\n"
# file: pack/__init__.py "WHERE = 'own'\n"
# file: pack/part.py "WHERE = 'own'\n"
# file: plugins/config.py "WHERE = 'plugins'\n"
# file: plugins/other/__init__.py "WHERE = 'plugins'\n"
# file: parts/part.py "WHERE = 'parts'\n"
# file: after/late.py "WHERE = 'after'\n"
import os
import sys

sys.path.insert(0, "plugins")
sys.path.append("after")

import config
import late

print(config.WHERE, late.WHERE)

# The package from `plugins` hides the whole package of the program.
import other

print(other.WHERE)
try:
    import other.inner
except ImportError as error:
    print(type(error).__name__, error)

import pack

pack.__path__.insert(0, os.path.abspath("parts"))
import pack.part

print(pack.WHERE, pack.part.WHERE)
