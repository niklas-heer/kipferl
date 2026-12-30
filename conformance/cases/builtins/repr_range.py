# behaviour: builtins.range.repr-and-equality
print(repr(range(10)))
print(range(2, 5), str(range(0, 10, 3)), f"{range(3, 0, -1)}", [range(0)])
print(range(3) == range(3), range(0) == range(5, 2), range(1, 3) != range(1, 3))
print(range(0, 3, 2) == range(0, 4, 2), range(3) == [0, 1, 2], range(3) == range(4))
print(hash(range(3)) == hash(range(0, 3, 1)), hash(range(0)) == hash(range(4, 1)))
print({range(3): "found"}[range(0, 3)])
