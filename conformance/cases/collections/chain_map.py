# behaviour: collections.ChainMap.looks-up-in-order-and-writes-to-the-first
from collections import ChainMap

defaults = {"color": "red", "user": "guest"}
options = ChainMap({"user": "admin"}, defaults)
print(options["user"], options["color"], options.get("size", 5), len(options), sorted(options), "color" in options)
options["color"] = "blue"
print(options.maps, defaults, options, dict(options) == {"color": "blue", "user": "admin"})
child = options.new_child({"user": "root"})
print(child["user"], child.parents["user"], sorted(child.items()), bool(ChainMap()))
del options["color"]
print(options["color"], options | {"x": 1})
try:
    options["missing"]
except KeyError as error:
    print(error)
