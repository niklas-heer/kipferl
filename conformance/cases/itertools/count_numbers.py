# behaviour: itertools.count.start-step-and-repr
from itertools import count, islice

print(list(islice(count(), 3)), list(islice(count(10, -3), 4)), list(islice(count(step=5, start=2), 3)))
print(list(islice(count(0.5, 0.25), 4)), list(islice(count(1, 0.5), 3)), list(islice(count(True), 2)))
print(count(), count(5), count(3, 1), count(3, 2), count(1.5), count(1.0, -2))
numbers = count(7, 2)
print(next(numbers), numbers, isinstance(numbers, count))
for arguments, options in ((("a",), {}), ((1, 2, 3), {}), ((), {"stat": 1}), ((None,), {})):
    try:
        print(count(*arguments, **options))
    except TypeError as error:
        print(type(error).__name__, error.args)
