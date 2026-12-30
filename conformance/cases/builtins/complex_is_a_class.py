# behaviour: builtins.complex.is-the-class-of-complex-numbers
import copy
import pickle
from typing import Optional, Union

numbers = (int, float, complex)
print(complex, type(1j) is complex, isinstance("a", numbers), isinstance(1j, numbers), isinstance(1, complex))
print(issubclass(int, complex), issubclass(complex, float), complex.__mro__)
print(int | complex, complex | None, Union[int, complex], Optional[complex])


def name(value):
    match value:
        case complex(real=1):
            return "real part 1"
        case 2j:
            return "2j"
        case -3 - 4j:
            return "-3-4j"
        case complex():
            return "complex"
        case int() | float():
            return "real"
        case _:
            return "other"


print([name(value) for value in (1 + 5j, 2j, -3 - 4j, 5j, 5, 1.5, "a")])
value = 1.5 - 2j
print(copy.copy(value) is value, copy.deepcopy([value])[0] is value, value is value, [1j].index(1j))
print(pickle.loads(pickle.dumps([value, complex("nan-infj"), complex])))
print(value.real, value.imag, value.conjugate(), value.__complex__(), value.__getnewargs__(), bool(0j), bool(1j))
print({1: "a"}[1 + 0j], {1 + 0j: "b"}[1.0], hash(5 + 0j) == hash(5), {1j: 1, 1j: 2})
for call in (lambda: setattr(value, "real", 1), lambda: value.other, lambda: value < 1, lambda: int(value), lambda: float(value), lambda: value // 1, lambda: divmod(1, value)):
    try:
        print(call())
    except (AttributeError, TypeError) as error:
        print(type(error).__name__)
