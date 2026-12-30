# behaviour: runtime.imports.module-getattr
# file: old_names.py "def __getattr__(name):\n    return {'old': 5}[name]\n"
# known-failure: a function __getattr__ in a module is never called
# known-about: runtime.imports
# known-signature: AttributeError: 'module' object has no attribute 'old'
import old_names

print(old_names.old)
try:
    print(old_names.other)
except KeyError as error:
    print(type(error).__name__, error.args)
