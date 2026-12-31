# behaviour: types.ModuleType.shows-a-question-mark-without-a-name
# known-failure: a module without __name__ still shows its old name
# known-signature: stdout line 2: expected "<module '?'>", got "<module 'a'>"
# known-when: the program deletes the __name__ of a module
from types import ModuleType

module = ModuleType("a")
print(module)
del module.__name__
print(module)
