# behaviour: types.ModuleType.__doc__.explains-the-arguments
# known-failure: types.ModuleType has no text in __doc__
# known-signature: stdout line 1: expected 'Create a module object.', got 'None'
# known-when: the program reads the text in __doc__
from types import ModuleType

print(ModuleType.__doc__)
