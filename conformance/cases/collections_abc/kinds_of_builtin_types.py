# behaviour: collections.abc.MappingView.knows-the-views-of-a-dict
# behaviour: collections.abc.Reversible.knows-the-built-in-types
# behaviour: collections.abc.Collection.knows-the-built-in-types
# behaviour: collections.abc.Buffer.knows-the-built-in-types
import collections
from collections import abc

table = {"a": 1}
values = {
    "keys": table.keys(), "values": table.values(), "items": table.items(), "dict": table, "list": [], "tuple": (), "str": "",
    "bytes": b"", "bytearray": bytearray(), "set": set(), "frozenset": frozenset(), "range": range(3), "int": 1, "float": 1.5,
    "None": None, "deque": collections.deque(), "OrderedDict": collections.OrderedDict(), "Counter": collections.Counter(),
    "defaultdict": collections.defaultdict(int), "ChainMap": collections.ChainMap(), "UserDict": collections.UserDict(),
    "UserList": collections.UserList(), "iterator": iter([]), "reversed": reversed([]), "function": len,
}
kinds = [
    abc.MappingView, abc.KeysView, abc.ItemsView, abc.ValuesView, abc.Sized, abc.Container, abc.Reversible, abc.Collection,
    abc.Iterable, abc.Iterator, abc.Generator, abc.Hashable, abc.Callable, abc.Sequence, abc.MutableSequence, abc.Set, abc.MutableSet,
    abc.Mapping, abc.MutableMapping, abc.Buffer,
]
for name, value in values.items():
    print(name, [kind.__name__ for kind in kinds if isinstance(value, kind)])
    print(name, [kind.__name__ for kind in kinds if issubclass(type(value), kind)])
for name in ("keys", "items"):
    print(name, values[name] & {"a", ("a", 1)}, sorted(values[name] | set()), values[name].isdisjoint([]))
