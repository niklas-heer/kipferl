# behaviour: itertools.compress.keeps-selected-items
from itertools import compress, count, cycle

print(list(compress("ABCDEF", [1, 0, True, None, "x", []])))
print(list(compress("ABC", [0, 1])), list(compress(selectors=[1, 1], data="A")))
print(list(compress(range(10), cycle([1, 0, 0]))))
data = count()
print(list(compress(data, [0, 1, 1])), next(data))
try:
    print(compress("A"))
except TypeError as error:
    print(type(error).__name__, error.args)
