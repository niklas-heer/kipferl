# behaviour: builtins.iter.uses-getitem
class Squares:
    def __getitem__(self, index):
        if index > 3:
            raise IndexError(index)
        return index * index


print(list(Squares()), [*Squares()], 4 in Squares(), 5 in Squares())
print([number for number in Squares()], next(iter(Squares())))
first, *rest = Squares()
print(first, rest, max(Squares()), tuple(Squares()), dict(enumerate(Squares())))


class ByName:
    def __getitem__(self, key):
        return {"a": 1}[key]


try:
    list(ByName())
except KeyError as error:
    print(type(error).__name__, error)
