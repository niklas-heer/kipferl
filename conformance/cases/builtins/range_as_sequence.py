# behaviour: builtins.range.is-a-sequence
values = range(2, 20, 3)
down = range(5, 0, -2)
print(len(values), len(down), len(range(0)), len(range(10**12)))
print(bool(range(0)), bool(values), bool(range(-(2**62), 2**62)))
print(values.start, values.stop, values.step, down.start, down.stop, down.step)
print(values[0], values[-1], values[True], down[2], range(10**12)[-1])
print(values[1:3], values[::-1], values[5:1:-2], down[0:2], down[9:], values[:0])
print(5 in values, 6 in values, 20 in values, 5.0 in values, "5" in values, 3 in down, 10**11 in range(10**12))
print(values.index(5), values.index(8.0), values.count(5), values.count(6), values.count(5.0), down.index(True))
print(list(reversed(values)), list(reversed(down)), list(reversed(range(0))), next(reversed(range(10**12))))
for action in (
    lambda: values[9],
    lambda: values[-7],
    lambda: range(0)[0],
    lambda: values["a"],
    lambda: values[::0],
    lambda: values.index(6),
    lambda: values.index("a"),
    lambda: values.index(True),
    lambda: len(range(-(2**62), 2**62)),
):
    try:
        print(action())
    except (IndexError, TypeError, ValueError, OverflowError) as error:
        print(type(error).__name__, error)
