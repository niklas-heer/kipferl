# behaviour: collections.OrderedDict.pop.takes-its-arguments-by-name
import collections

entries = collections.OrderedDict(a=1, b=2, c=3)
print(entries.pop(key="a"), entries.pop("x", default=None), entries.pop(key="x", default=5), entries.pop("b", default=5), entries.pop("x", 7), entries)
try:
    entries.pop(key="x")
except KeyError as error:
    print(repr(error))
