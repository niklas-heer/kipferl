# behaviour: builtins.set.takes-any-iterable
for wrong in [0, None, 5]:
    try:
        print(set(wrong))
    except TypeError as error:
        print(type(error).__name__, error.args)


class Names(set):
    pass


print(repr(Names(["a"])), repr(Names()), sorted(Names([1]) | {2}))
print({1} <= {1, 2}, {1} < {1}, {1, 2} >= {1}, {1, 2} > {1}, {1} <= {2})
values = {1}
values.update([2], (3,))
print(sorted(values), sorted(values.union([4], [5])), sorted(values.union()))
print(sorted(values.intersection([1, 2], [2, 3])), sorted(values.difference([1], [2])))
