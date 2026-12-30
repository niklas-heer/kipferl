# behaviour: collections.ChainMap.pops-only-from-the-first-mapping
from collections import ChainMap

options = ChainMap({"user": "admin"}, {"color": "red"})
print(options.pop("user"), options.maps)
try:
    options.pop("color")
except KeyError as error:
    print(error)
