# behaviour: builtins.reversed.iterator-and-protocol
backwards = reversed([1, 2, 3])
print(next(backwards), list(backwards), list(backwards))
print(list(reversed("abc")), list(reversed((1, 2))), list(reversed(range(3))), list(reversed(b"ab")))
table = {"a": 1, "b": 2}
print(list(reversed(table)), list(reversed(table.keys())), list(reversed(table.values())))
print(list(reversed(table.items())), next(reversed([]), "empty"))


class Sequence:
    def __len__(self):
        return 3

    def __getitem__(self, index):
        print("item", index)
        return index * 2


class Own:
    def __reversed__(self):
        return iter([9, 8])


class Refuses(Sequence):
    __reversed__ = None


print([item for item in reversed(Sequence())], list(reversed(Own())))
try:
    reversed(Refuses())
except TypeError as error:
    print(error)
