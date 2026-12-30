# behaviour: cmath.sqrt.returns-complex
# behaviour: cmath.polar.handles-special-values
# behaviour: cmath.rect.handles-special-values
# behaviour: cmath.phase.handles-signed-zeros
# behaviour: cmath.exp.raises-on-domain-and-overflow
# profiles: full
import cmath
import math

root = cmath.sqrt(4)
print(type(root).__name__, root)

# Signed zeros preserve branch cut signs
for x in (-0.0, 0.0):
    for y in (-0.0, 0.0):
        z = complex(x, y)
        p = cmath.phase(z)
        t = cmath.tanh(z)
        a = cmath.atan(z)
        h = cmath.atanh(z)
        s = cmath.sqrt(z)
        print(
            math.copysign(1.0, p),
            f"{p:.4f}",
            math.copysign(1.0, t.real),
            math.copysign(1.0, t.imag),
            math.copysign(1.0, a.real),
            math.copysign(1.0, a.imag),
            math.copysign(1.0, h.real),
            math.copysign(1.0, h.imag),
            math.copysign(1.0, s.real),
            math.copysign(1.0, s.imag),
        )

# Large values scale without spurious overflow
huge = complex(1e308, 1e308)
print(
    cmath.isfinite(cmath.sqrt(huge)),
    cmath.isfinite(cmath.log(huge)),
    cmath.isfinite(cmath.acos(huge)),
    cmath.isfinite(cmath.asinh(huge)),
    cmath.isfinite(cmath.tanh(huge)),
)

# Domain and range errors
for label, fn in (
    ("log(0)", lambda: cmath.log(0)),
    ("log(2,1)", lambda: cmath.log(2, 1)),
    ("log(2,0)", lambda: cmath.log(2, 0)),
    ("atanh(1)", lambda: cmath.atanh(1)),
    ("atan(1j)", lambda: cmath.atan(1j)),
    ("exp(710.5)", lambda: cmath.exp(710.5)),
    ("exp(1+infj)", lambda: cmath.exp(complex(1.0, float("inf")))),
    ("rect(1,inf)", lambda: cmath.rect(1.0, float("inf"))),
    ("polar(huge)", lambda: cmath.polar(complex(1.4e308, 1.4e308))),
):
    try:
        fn()
    except Exception as exc:
        print(label, type(exc).__name__, exc)

# Polar / rect / log(0, 2) / constants
print(cmath.rect(0.0, float("inf")))
r02 = cmath.log(0, 2)
print(math.isinf(r02.real) and r02.real < 0, math.isnan(r02.imag))
print(
    cmath.isfinite(1 + 2j),
    cmath.isinf(cmath.infj),
    cmath.isnan(cmath.nanj),
    repr(cmath.infj),
    repr(cmath.nanj),
)

# User object conversions
class AsComplex:
    def __complex__(self):
        return 3 + 4j

class AsFloat:
    def __float__(self):
        return 4.0

class AsIndex:
    def __index__(self):
        return 9

print(cmath.sqrt(AsComplex()), cmath.sqrt(AsFloat()), cmath.sqrt(AsIndex()))

# Function names stay intact even when bound to another global name (like `f`).
for f in (cmath.log, cmath.log10, cmath.acos, cmath.rect, cmath.isclose):
    print(f.__name__)

# Ellipsis is rejected as a base, not treated as omitted.
try:
    cmath.log(2, ...)
except TypeError as exc:
    print("log(2,...)", type(exc).__name__)
