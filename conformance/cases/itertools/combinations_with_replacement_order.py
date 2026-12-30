# behaviour: itertools.combinations_with_replacement.order-and-length
from itertools import combinations_with_replacement

print(["".join(row) for row in combinations_with_replacement("ABC", 2)])
print(list(combinations_with_replacement([0, 1], 4)))
print(list(combinations_with_replacement("", 0)), list(combinations_with_replacement("", 2)))
try:
    print(combinations_with_replacement("AB", -1))
except ValueError as error:
    print(type(error).__name__, error.args)
