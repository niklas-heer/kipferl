# behaviour: builtins.round.even-digit-in-the-middle
print([round(value) for value in (0.5, 1.5, 2.5, -0.5, -2.5, 4.999999, True, 7)])
print([round(value, 2) for value in (2.675, 1.005, 0.125, 1e300, -0.001, 5)])
print([round(value, -1) for value in (25.0, 15.0, 5.0, -15.0, 14.999999999999998, -1.5, 25, 15, -5)])
print(round(5e299, -300), round(4e299, -300), round(1.5, 400), round(1234, -9), round(2.5, None))
for value, digits in [(1.7e308, -308), (1.5, "a"), (2, 1.5), ("a", 1)]:
    try:
        print(round(value, digits))
    except (OverflowError, TypeError) as error:
        print(type(error).__name__, error)
