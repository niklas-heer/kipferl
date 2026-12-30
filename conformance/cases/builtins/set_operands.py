# behaviour: builtins.set.operators-and-iterables
table = {2: "b", 3: "c"}
small = set([1, 2])
print(sorted(small | table.keys()), small & table.keys(), small - table.keys(), sorted(small ^ table.keys()))
print(small.intersection(iter([2, 1])), set([1, 2, 3]).difference(iter([3, 1])))
print(sorted(small.union([3, 2])), sorted(small.symmetric_difference([2, 5])))
print(small.issubset(iter([3, 2, 1])), small.issuperset([1]), small.isdisjoint([5]), small.isdisjoint((1,)))
