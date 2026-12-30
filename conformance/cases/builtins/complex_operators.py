# behaviour: builtins.complex.operators-follow-cpython
inf, nan = float("inf"), float("nan")
values = [0j, 1j, 1.5 - 2.5j, complex(-0.0, -0.0), complex(1e300, 1e300), complex(inf, nan), 3, True, 1.5, -0.0, inf]
operators = {
    "+": lambda a, b: a + b,
    "-": lambda a, b: a - b,
    "*": lambda a, b: a * b,
    "/": lambda a, b: a / b,
    "==": lambda a, b: a == b,
    "!=": lambda a, b: a != b,
}
for name, operator in operators.items():
    for a in values:
        for b in values:
            try:
                print(a, name, b, operator(a, b))
            except ZeroDivisionError as error:
                print(a, name, b, error)
for power in (0, 1, 2, 7, -1, -3, 100, 2.0, 1 + 0j):
    print(power, [(1 + 1j) ** power, (2 - 1j) ** power], 1j**power)
for call in (lambda: 0j**-1, lambda: 0j**1j, lambda: 0**1j, lambda: (1e200 + 1j) ** 2, lambda: abs(complex(1e308, 1e308) * 1.5), lambda: pow(1j, 2, 3), lambda: 1j + "a", lambda: [1] * 1j, lambda: 1j % 2, lambda: 1j < 2, lambda: 2 >= 1j):
    try:
        print(call())
    except (ArithmeticError, TypeError, ValueError) as error:
        print(type(error).__name__, error)
print(abs(3 + 4j), -(1 + 0j), +1j, 2**62 + 1 == complex(2**62), 2**62 == complex(2**62), sum([1j, 1, 2.5]))
