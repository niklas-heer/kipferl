# behaviour: itertools.accumulate.totals-function-and-initial
import operator
from itertools import accumulate

print(list(accumulate([1, 2, 3, 4])), list(accumulate("abc")), list(accumulate([0.5, 1])))
print(list(accumulate([1, 2, 3, 4], operator.mul)), list(accumulate([3, 1, 5, 2], func=max)))
print(list(accumulate([1, 2], initial=100)), list(accumulate([], initial=5)), list(accumulate([])))
print(list(accumulate([1, 2], initial=None)), list(accumulate([None])))
print(list(accumulate([1000, -50, 200], lambda total, change: total * 2 + change)))
try:
    print(accumulate([1], None, 5))
except TypeError as error:
    print(type(error).__name__, error.args)
totals = accumulate([1, "a", 2])
print(next(totals))
try:
    print(next(totals))
except TypeError as error:
    print(type(error).__name__)
print(next(totals), next(totals, "end"))
