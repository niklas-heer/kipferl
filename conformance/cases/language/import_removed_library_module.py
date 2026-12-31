# behaviour: sys.modules.makes-a-new-library-module-after-removal
# known-failure: A built-in module removed from sys.modules comes back as the same object, not as a new one
# known-signature: stdout line 3: expected 'False', got 'True'
# known-when: the program removes a built-in module from sys.modules
import sys

import json

first = json
del sys.modules["json"]
import json

print(json.dumps([1]), first.dumps([1]))
print(json is sys.modules["json"])
print(json is first)
