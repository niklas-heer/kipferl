# behaviour: itertools.starmap.unpacks-each-item
from itertools import starmap

print(list(starmap(pow, [(2, 5), [3, 2], iter((10, 3))])))
print(list(starmap(lambda *values: values, ["ab", (), {"k": 1}])))
lazy = starmap(divmod, [(7, 2), (1, 0), (9, 4)])
print(next(lazy))
try:
    print(next(lazy))
except ZeroDivisionError as error:
    print(type(error).__name__)
print(next(lazy), next(lazy, "end"))
for arguments in ((pow,), (pow, 3), (pow, [1])):
    try:
        print(list(starmap(*arguments)))
    except TypeError as error:
        print(type(error).__name__, error.args)
