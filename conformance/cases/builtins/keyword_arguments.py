# behaviour: builtins.round.takes-its-arguments-by-name
# behaviour: builtins.int.takes-only-the-base-by-name
# behaviour: builtins.complex.takes-its-arguments-by-name
print(round(number=2.5), round(number=2.567, ndigits=1), round(2.567, ndigits=2), round(**{"number": 25, "ndigits": -1}))
print(int("ff", base=16), int(*["11"], **{"base": 2}))
print(complex(), complex(imag=2), complex(real=1, imag=3), complex(1, imag=2))
calls = [
    lambda: round(),
    lambda: round(ndigits=1),
    lambda: round(1, 2, 3),
    lambda: round(1, number=2),
    lambda: round(1, foo=2),
    lambda: int(base=10),
    lambda: int(x="5"),
    lambda: int("5", 10, base=3),
]
for call in calls:
    try:
        print(call())
    except TypeError as error:
        print(error)
