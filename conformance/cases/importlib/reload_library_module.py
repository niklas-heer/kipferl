# behaviour: importlib.reload.runs-a-library-module-again
# known-failure: importlib.reload() does not load a built-in module again and raises ImportError
# known-signature: ImportError: Kipferl cannot reload the built-in module 'json'
# known-when: the module belongs to Python and is not a file of yours
import importlib
import json

json.dumps = None
print(importlib.reload(json) is json, json.dumps([1]))
