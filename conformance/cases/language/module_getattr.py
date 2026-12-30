# behaviour: runtime.imports.module-getattr
# file: old_names.py "def __getattr__(name):\n    return {'old': 5}[name]\n"
import old_names

print(old_names.old)
try:
    print(old_names.other)
except KeyError as error:
    print(type(error).__name__, error.args)
