# behaviour: builtins.hash.nested-containers-have-no-depth-limit
value = ()
same = ()
for _ in range(12000):
    value = (value,)
    same = (same,)
print(hash(value) == hash(same))

value = frozenset()
same = frozenset()
for _ in range(12000):
    value = frozenset([value])
    same = frozenset([same])
print(hash(value) == hash(same))

print(hash(frozenset([1, 2, 3])) == hash(frozenset([3, 1, 2])))
print(hash(frozenset([1, "a"])) == hash(frozenset(["a", 1.0])))
print(hash(frozenset()) == hash(frozenset([])))
print(hash(frozenset([1])) == hash(frozenset([2])))
print(len({frozenset([a, b]) for a in range(40) for b in range(40)}))
