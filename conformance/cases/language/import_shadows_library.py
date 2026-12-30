# behaviour: runtime.imports.script-folder-before-the-library
# modes: raw
# file: random.py "def choice(values): return 'my own choice'\n"
# known-failure: a module of the standard library wins over a file of the same name next to the script
# known-signature: stdout line 1: expected 'my own choice', got 'an option'
# known-about: syntax.Import
import random

print(random.choice(["an option"]))
