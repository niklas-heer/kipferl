# behaviour: builtins.repr.float-exponent-from-1e16
for value in [1e15, 1e16, 1e17, 12345678901234568.0, 9999999999999998.0, 1234567890123456.0, 1000000000000000.5]:
    print(repr(value), str(-value), f"{value}", [value])
for value in [1e-4, 1e-5, 1.5e-7, 5e-324, 2.2250738585072014e-308, 0.1 + 0.2, 1 / 3, 1e22, 1.7976931348623157e308, -0.0]:
    print(repr(value))
