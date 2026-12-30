# behaviour: types.ModuleType.cannot-be-copied-or-pickled
import copy
import pickle
import sys
from types import ModuleType

for function in (copy.copy, copy.deepcopy, pickle.dumps):
    for module in (sys, ModuleType("made")):
        try:
            print(function(module))
        except TypeError as error:
            print(error)
