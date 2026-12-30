# behaviour: itertools.groupby.argument-errors
from itertools import groupby

for arguments, options in (((), {}), (([], None, 1), {}), (([],), {"kye": 1}), ((5,), {}), (([],), {"iterable": []})):
    try:
        print(groupby(*arguments, **options))
    except TypeError as error:
        print(type(error).__name__, error.args)


def key(value):
    print("key", value)
    return 10 // value


groups = groupby([5, 0, 2], key)
try:
    for name, group in groups:
        print(name, list(group))
except ZeroDivisionError as error:
    print(type(error).__name__)
print([(name, list(group)) for name, group in groups])
