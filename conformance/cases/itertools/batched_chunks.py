# behaviour: itertools.batched.tuples-of-a-size
from itertools import batched

print(list(batched("ABCDEFG", 3)), list(batched([], 2)), list(batched(iterable=[1, 2], n=5)))
source = iter(range(7))
batches = batched(source, 2)
print(next(batches), next(source), next(batches), list(batches))
for arguments in (("AB", 0), ("AB", 1.0), ("AB",)):
    try:
        print(batched(*arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error.args)
