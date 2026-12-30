# behaviour: itertools.filterfalse.keeps-rejected-items
from itertools import filterfalse

print(list(filterfalse(lambda number: number % 3, range(10))))
print(list(filterfalse(None, [0, 1, "", "a", None, [], [0]])))
print(list(filterfalse(str.isdigit, ["1", "a", "22", ""])))
try:
    print(filterfalse(None))
except TypeError as error:
    print(type(error).__name__, error.args)
