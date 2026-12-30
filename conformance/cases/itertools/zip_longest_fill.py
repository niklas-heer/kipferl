# behaviour: itertools.zip_longest.fills-short-inputs
from itertools import zip_longest

print(list(zip_longest("ABCD", "xy", fillvalue="-")))
print(list(zip_longest([1], [], (1, 2, 3))))
print(list(zip_longest()), list(zip_longest([])), list(zip_longest([1, 2])))
print([left == right for left, right in zip_longest("abc", "abd")])

rows = zip_longest(iter([1]), iter([2, 3]))
print(next(rows), next(rows), next(rows, "end"), next(rows, "end"))
for arguments, options in ((([1],), {"fill": 0}), ((1,), {})):
    try:
        print(zip_longest(*arguments, **options))
    except TypeError as error:
        print(type(error).__name__, error.args)


def broken():
    yield 1
    raise KeyError("lost")


rows = zip_longest("ab", broken())
print(next(rows))
try:
    print(next(rows))
except KeyError as error:
    print(type(error).__name__, error.args)
print(next(rows, "end"))
