# behaviour: math.nextafter.several-steps
# behaviour: math.ulp.known-values
import math

inf, nan = math.inf, math.nan
print(math.nextafter(1, 2), math.nextafter(1, 0), math.nextafter(0.0, 1), math.nextafter(0.0, -1), math.nextafter(1, 1))
print(math.nextafter(1.0, inf, steps=3), math.nextafter(1.0, 5.0, steps=0), math.nextafter(5e-324, -1.0, steps=2))
print(math.nextafter(-5e-324, 1.0, steps=1), math.nextafter(1.0, 1.5, steps=2**62), math.nextafter(nan, 1.0), math.nextafter(1.0, nan, steps=4))
print(math.nextafter(1.7976931348623157e308, inf), math.nextafter(inf, 0.0))
try:
    math.nextafter(1.0, 2.0, steps=-1)
except ValueError as error:
    print(type(error).__name__, error)
print([math.ulp(value) for value in (1, -1, 0.0, 1e16, 5e-324, 1.7976931348623157e308, inf, nan)])
