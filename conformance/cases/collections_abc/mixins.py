# behaviour: collections.abc.Sequence.adds-methods-to-small-containers
from collections.abc import Mapping, MutableMapping, MutableSequence, Sequence


class Letters(Sequence):
    def __init__(self, text):
        self.text = text

    def __getitem__(self, index):
        return self.text[index]

    def __len__(self):
        return len(self.text)


class Store(MutableMapping):
    def __init__(self):
        self.data = {}

    def __getitem__(self, key):
        return self.data[key]

    def __setitem__(self, key, value):
        self.data[key] = value

    def __delitem__(self, key):
        del self.data[key]

    def __iter__(self):
        return iter(self.data)

    def __len__(self):
        return len(self.data)


letters = Letters("hello")
print([letter for letter in letters], "l" in letters, letters.index("l"), letters.count("l"), [letter for letter in letters.__reversed__()])
store = Store()
store.update({"a": 1}, b=2)
print([pair for pair in store.items()], [key for key in store.keys()], [value for value in store.values()], store.get("c", 9), "a" in store, store == {"a": 1, "b": 2})
print(store.pop("a"), store.setdefault("c", 3), store.popitem(), len(store), isinstance(store, Mapping))
store.clear()
print(len(store))
try:
    store.pop("gone")
except KeyError as error:
    print(repr(error))


class Half(MutableSequence):
    size = 0


try:
    Half()
except TypeError as error:
    print(error)
