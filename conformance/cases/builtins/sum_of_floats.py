# behaviour: builtins.sum.adds-up-rounding-errors
print(sum([0.1] * 10), sum([1e100, 1.0, -1e100]), sum([1, 0.1, 0.2]), sum([0.1] * 3, 0.1), sum([-0.0], -0.0))
print(sum([True, True]), sum([[1], [2]], []), sum([1, 2], start=3), sum([], 5), sum({1: 2, 3: 4}))
for values, start in [(["a"], ""), ([b"a"], b""), ([1, "a"], 0), (5, 0)]:
    try:
        sum(values, start)
    except TypeError as error:
        print(type(error).__name__, error)
