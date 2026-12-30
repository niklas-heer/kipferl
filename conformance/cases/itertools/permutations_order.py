# behaviour: itertools.permutations.order-and-length
from itertools import permutations

print(["".join(row) for row in permutations("ABC")])
print(["".join(row) for row in permutations("ABCD", 2)])
print(list(permutations([1, 1, 2], r=2)))
print(list(permutations([])), list(permutations("AB", 0)), list(permutations("AB", 3)), list(permutations([1, 2], None)))
print(list(permutations(range(5)))[57:61])
for arguments in (("AB", -1), ("AB", 1.5), (), (3,)):
    try:
        print(permutations(*arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error.args)
