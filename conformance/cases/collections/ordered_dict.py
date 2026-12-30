# behaviour: collections.OrderedDict.moves-and-compares-in-order
from collections import OrderedDict

entries = OrderedDict([("a", 1), ("b", 2)])
entries["c"] = 3
print(entries, list(entries), entries.popitem(), entries.popitem(last=False), OrderedDict())
entries = OrderedDict(a=1, b=2, c=3)
entries.move_to_end("a")
print(list(entries.items()))
entries.move_to_end("c", last=False)
print(list(entries), list(reversed(entries)), dict(entries))
print(entries == {"a": 1, "b": 2, "c": 3}, entries == OrderedDict(a=1, b=2, c=3), entries | {"d": 4})
print(OrderedDict.fromkeys("xy", 0), entries.copy() == entries, entries.pop("b"), entries.get("b"), entries)
for action in (lambda: entries.move_to_end("missing"), lambda: OrderedDict().popitem()):
    try:
        action()
    except KeyError as error:
        print(error)
