# behaviour: math.log.given-base
# behaviour: math.log.error-texts
# behaviour: math.log2.exact-powers
# behaviour: math.log10.exact-powers
import math

print(math.log(1), math.log(8, 2), math.log(100, 10), math.log(math.inf), math.log(math.nan), math.log(1, 5))
print([math.log2(2**n) for n in (0, 1, 10, 62)], math.log2(0.125), [math.log10(10**n) for n in (0, 1, 3, 15)], math.log10(True))
for values in ((0,), (-1,), (-0.0,), (8, 1), (8, 0), (8, -2), ("a",), (2, "a")):
    try:
        print(math.log(*values))
    except (ValueError, ZeroDivisionError, TypeError) as error:
        print(type(error).__name__, error)
for function in (math.log2, math.log10):
    try:
        print(function(0))
    except ValueError as error:
        print(type(error).__name__, error)
