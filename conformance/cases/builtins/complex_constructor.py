# behaviour: builtins.complex.converts-numbers-and-objects
class Own:
    def __init__(self, value):
        self.value = value

    def __complex__(self):
        return self.value


class Real:
    def __init__(self, value):
        self.value = value

    def __float__(self):
        return self.value


class Index:
    def __index__(self):
        return 7


print(complex(), complex(3), complex(True, 2), complex(imag=2), complex(real=1.5, imag=-0.0), complex(1j), complex(1j, 1j), complex(2, 1 + 1j))
print(complex(Own(2 + 3j)), complex(Own(1j), Own(1j).value), complex(Real(2.5)), complex(Index()), complex(Real(1.0), Index()), complex(real="1j"))
number = 1 + 2j
print(complex(number) is number)
calls = [
    lambda: complex(1, 2, 3),
    lambda: complex(other=1),
    lambda: complex(1, real=1),
    lambda: complex("1", 2),
    lambda: complex(1, "2"),
    lambda: complex(None),
    lambda: complex([]),
    lambda: complex(b"1"),
    lambda: complex(1, None),
    lambda: complex(1, Own(1j)),
    lambda: complex(Own(5)),
    lambda: complex(Real(2)),
    lambda: complex(None, Real(2)),
]
for call in calls:
    try:
        print(call())
    except TypeError as error:
        print(error)
