# behaviour: itertools.groupby.group-ends-when-the-next-one-starts
from itertools import groupby

groups = groupby("AABBC")
key, first = next(groups)
print(key, next(first))
key, second = next(groups)
print(key, list(first), list(second))
print([(key, list(group)) for key, group in list(groupby("AAB"))])

source = iter([1, 1, 2, 2, 3])
groups = groupby(source)
key, ones = next(groups)
print(key, next(ones), next(source))
print(list(ones), list(source), next(groups)[0], next(groups, "end"), next(groups, "end"))
print(iter(groups) is groups)
