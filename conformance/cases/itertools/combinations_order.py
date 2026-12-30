# behaviour: itertools.combinations.order-and-length
from itertools import combinations

print(["".join(row) for row in combinations("ABCD", 2)])
print(list(combinations(range(5), 4)), list(combinations(iterable="aab", r=2)))
print(list(combinations("AB", 0)), list(combinations("AB", 3)), list(combinations([], 0)))
print(list(combinations(range(8), 5))[20:24])
for arguments in (("AB", -1), ("AB", "2"), ("AB",), (3, 1)):
    try:
        print(combinations(*arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error.args)
