# behaviour: math.frexp.special-values
# behaviour: math.modf.special-values
# behaviour: math.ldexp.values-and-errors
# behaviour: math.trunc.asks-the-object
import math


class Real:
    def __float__(self):
        return 2.5

    def __trunc__(self):
        return "truncated"

    def __floor__(self):
        return "floor"

    def __ceil__(self):
        return "ceiling"


values = (0.0, -0.0, 1, -3.75, 5e-324, 1e300, math.inf, -math.inf, math.nan)
print([math.frexp(value) for value in values])
print([math.modf(value) for value in values])
print(math.ldexp(0.75, 3), math.ldexp(1, -2000), math.ldexp(-1, -(2**62)), math.ldexp(0.0, 2**62), math.ldexp(math.inf, 5), math.ldexp(1, True))
try:
    math.ldexp(1.0, 2.0)
except TypeError as error:
    print(type(error).__name__, error)
print(math.trunc(Real()), math.floor(Real()), math.ceil(Real()), math.sqrt(Real()) ** 2 > 2.49, math.trunc(-2.7), math.ceil(-0.5))
for function, value in (
    (math.trunc, "a"),
    (math.floor, "a"),
    (math.floor, math.inf),
    (math.ceil, math.nan),
    (math.fabs, None),
    (math.isnan, "a"),
):
    try:
        print(function(value))
    except (TypeError, OverflowError, ValueError) as error:
        print(type(error).__name__, error)
