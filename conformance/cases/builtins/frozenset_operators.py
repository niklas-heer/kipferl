# behaviour: builtins.frozenset.mixes-with-set
fixed = frozenset([1, 2, 3])
plain = {2, 3, 4}


def show(value):
    print(type(value).__name__, sorted(value))


show(fixed & plain)
show(plain & fixed)
show(fixed | plain)
show(plain | fixed)
show(fixed - plain)
show(plain - fixed)
show(fixed ^ plain)
show(plain ^ fixed)
show(fixed.union([7], (8,)))
show(fixed.intersection([1, 2], [2]))
show(fixed.difference([1], [2]))
show(fixed.symmetric_difference([1, 9]))
print(fixed <= {1, 2, 3}, fixed < {1, 2, 3}, fixed < {1, 2, 3, 4}, fixed >= {1}, fixed > {1, 5})
print({1} <= fixed, {1} < fixed, {1, 2, 3} >= fixed, {1, 2, 3} > fixed)
print(fixed.issubset([1, 2, 3, 4]), fixed.issuperset([1]), fixed.isdisjoint({7}))

both = fixed
both |= {9}
show(both)
show(fixed)
for operation in [lambda: fixed | [1], lambda: fixed < [1], lambda: [1] & fixed]:
    try:
        operation()
    except TypeError as error:
        print(type(error).__name__)
