# behaviour: builtins.repr.shortest-text-of-a-float
print([2.0**-24, 2.0**-44, 2.0**-25, 2.0**-1074, 2.0**-1022, 2.0**89, 2.0**1023])
print([str(2.0**exponent) == repr(2.0**exponent) and float(repr(2.0**exponent)) == 2.0**exponent for exponent in (-30, -7, 0, 60, 122)])
print([0.1 + 0.2, 1 / 3, 1e15, 1e16, 123456789012345680.0, 0.0001, 0.00001234, 1e22, 1e23, -0.0, 5e-324, 1.7976931348623157e308])
