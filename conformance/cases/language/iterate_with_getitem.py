# behaviour: builtins.iter.uses-getitem
# known-failure: objects that only have __getitem__ cannot be iterated
# known-signature: TypeError: 'Squares' object is not iterable
class Squares:
    def __getitem__(self, index):
        if index > 3:
            raise IndexError(index)
        return index * index


print(list(Squares()), [*Squares()], 4 in Squares(), 5 in Squares())
print([number for number in Squares()], next(iter(Squares())))
