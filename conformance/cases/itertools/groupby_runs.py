# behaviour: itertools.groupby.groups-runs-of-equal-keys
from itertools import groupby

for key, group in groupby("AAABBCAA"):
    print(repr(key), list(group))
for key, group in groupby([1, 3, 2, 4, 5], key=lambda number: number % 2):
    print(key, list(group))
for key, group in groupby([0, False, 0.0, None, None, ""]):
    print(repr(key), list(group))
print([key for key, _ in groupby("AABBC")])
print([(key, next(group)) for key, group in groupby("AABBC")])
print(list(groupby([])))

words = sorted(["pear", "fig", "plum", "kiwi", "apple"], key=len)
print({size: list(names) for size, names in groupby(words, len)})
