# behaviour: math.isclose.given-tolerances
# behaviour: math.isclose.special-values
import math

print(math.isclose(1, 1 + 1e-10), math.isclose(1, 1.1), math.isclose(0, 1e-12))
print(math.isclose(1, 1.1, rel_tol=0.2), math.isclose(1, 1.1, abs_tol=0.2), math.isclose(1, 2, abs_tol=1))
print(math.isclose(math.inf, math.inf), math.isclose(math.inf, 1), math.isclose(math.inf, -math.inf, abs_tol=math.inf))
print(math.isclose(math.nan, math.nan), math.isclose(0.1 + 0.2, 0.3), math.isclose(True, 1.0))
for tolerances in ({"rel_tol": -1}, {"abs_tol": -0.5}):
    try:
        print(math.isclose(1, 1, **tolerances))
    except ValueError as error:
        print(type(error).__name__, error)
try:
    math.isclose("a", 1)
except TypeError as error:
    print(type(error).__name__, error)
