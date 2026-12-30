# behaviour: itertools.tee.independent-iterators
import copy
from itertools import count, tee

first, second = tee(iter([1, 2, 3]))
print(next(first), next(first), next(second), list(first), list(second), list(first))
print([list(part) for part in tee("ab", 3)], tee([1], 0), len(tee([1], 1)))
ahead, behind = tee(count())
print([next(ahead) for _ in range(5)], next(behind))
twin = copy.copy(behind)
print(next(twin), next(twin), next(behind), next(ahead))
again, _ = tee(behind)
print(again is behind)
for arguments in (([1], -1), (5,), ()):
    try:
        print(tee(*arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error.args)
left, right = tee(range(200000))
print(sum(left), sum(right))
