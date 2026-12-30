# behaviour: builtins.frozenset.hashable-set
empty = frozenset()
some = frozenset([3, 1, 2, 3])
print(repr(empty), repr(frozenset([1])), len(some), sorted(some), 2 in some, 5 in some)
print(repr(frozenset(["a"])), bool(empty), bool(some))
print(hash(some) == hash(frozenset([1, 2, 3])), hash(empty) == hash(frozenset()))
print({some: "found"}[frozenset({2, 3, 1})])
members = {frozenset({1, 2}), frozenset({2, 1}), frozenset()}
print(len(members), frozenset({1, 2}) in members)
print({1, 2} in members, {5} in members)
print(some == {1, 2, 3}, {1, 2, 3} == some, some != {1}, some == [1, 2, 3])
print(frozenset(some) is some, some.copy() is some)
print(isinstance(some, frozenset), isinstance(some, set), isinstance({1}, frozenset))

for name in ["add", "remove", "discard", "pop", "clear", "update"]:
    try:
        getattr(some, name)
    except AttributeError as error:
        print(type(error).__name__, error.args)
try:
    hash({1})
except TypeError as error:
    print(type(error).__name__, error.args)
for wrong in [5, None]:
    try:
        frozenset(wrong)
    except TypeError as error:
        print(type(error).__name__, error.args)


class Flags(frozenset):
    pass


flags = Flags([1])
print(repr(flags), flags == {1}, type(flags | {2}).__name__)
