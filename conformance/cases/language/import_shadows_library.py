# behaviour: runtime.imports.script-folder-before-the-library
# modes: raw
# file: random.py "WHERE = 'beside the script'\n"
# known-failure: built-in modules win over a file of the same name next to the script
# known-signature: AttributeError: 'module' object has no attribute 'WHERE'
# known-about: syntax.Import
import random

print(random.WHERE)
