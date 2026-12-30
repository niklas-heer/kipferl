# behaviour: cmath.isclose.compares-the-distance-of-two-numbers
# behaviour: cmath.isclose.takes-tolerances
# profiles: full
import cmath

inf, nan = float("inf"), float("nan")
pairs = [(1, 1), (1 + 1j, 1 + 1.0000000001j), (1e9 + 1j, 1e9 + 2j), (1j, 1.1j), (0, 1e-12), (inf, inf), (complex(inf, 1), complex(inf, 2)), (nan, nan), (1e9 + 0j, 1e9)]
for a, b in pairs:
    print(a, b, cmath.isclose(a, b), cmath.isclose(a, b, rel_tol=0.2), cmath.isclose(a, b, abs_tol=0.01), cmath.isclose(a, b, rel_tol=0.0))
for options in ({"rel_tol": -1.0}, {"abs_tol": -0.5}):
    try:
        cmath.isclose(1, 1, **options)
    except ValueError as error:
        print(error)
try:
    cmath.isclose(1, 1, 0.5)
except TypeError as error:
    print(type(error).__name__)
