# behaviour: collections.ChainMap.pops-only-from-the-first-mapping
# known-failure: dict.pop() returns None for a missing key
# known-signature: stdout line 2: expected '"Key not found in the first mapping: \'color\'"', got nothing
from collections import ChainMap

options = ChainMap({"user": "admin"}, {"color": "red"})
print(options.pop("user"), options.maps)
try:
    options.pop("color")
except KeyError as error:
    print(error)
