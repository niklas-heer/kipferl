# behaviour: itertools.repeat.times-and-repr
from itertools import islice, repeat

print(list(repeat("x", 3)), list(repeat(1, 0)), list(repeat(1, -5)), list(repeat(object=2, times=2)))
print(list(islice(repeat([]), 2)), list(zip(range(3), repeat(2))))
print(repeat("x", 3), repeat([1]), repeat(None, times=-1))
left = repeat(1, 3)
print(next(left), left)
for arguments, options in (((), {}), ((1, "2"), {}), ((1, None), {}), ((1, 2, 3), {}), ((1,), {"n": 1})):
    try:
        print(repeat(*arguments, **options))
    except TypeError as error:
        print(type(error).__name__, error.args)
