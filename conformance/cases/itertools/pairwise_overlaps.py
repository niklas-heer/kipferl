# behaviour: itertools.pairwise.overlapping-pairs
from itertools import pairwise

print(list(pairwise("ABCD")), list(pairwise([1])), list(pairwise([])))
print([after - before for before, after in pairwise([3, 10, 4])])
source = iter([1, 2, 3, 4])
pairs = pairwise(source)
print(next(pairs), next(source), next(pairs), next(pairs, "end"), next(pairs, "end"))
try:
    print(pairwise())
except TypeError as error:
    print(type(error).__name__, error.args)
