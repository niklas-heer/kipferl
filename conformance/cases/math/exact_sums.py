# behaviour: math.fsum.exact-result
# behaviour: math.fsum.error-texts
# behaviour: math.sumprod.exact-result
import math

inf, nan = math.inf, math.nan
print(sum([0.1] * 10), math.fsum([0.1] * 10), math.fsum(x / 10 for x in range(4)), math.fsum([]))
print(math.fsum([1e16, 1, -1e16]), math.fsum([1e100, 1.0, -1e100, 1e-100, 1e50, -1.0, -1e50]), math.fsum([-0.0]))
print(math.fsum([2.0**53, 1.0, 2.0**-100]), math.fsum([2.0**53, -0.5, -(2.0**-54)]), math.fsum([1, True, 2.5]))
print(math.fsum([inf, 1]), math.fsum([-inf, -inf]), math.fsum([inf, nan]))
for values in ([inf, -inf], [1e308, 1e308], ["a"], [None]):
    try:
        print(math.fsum(values))
    except (ValueError, OverflowError, TypeError) as error:
        print(type(error).__name__, error)
print(math.sumprod([1, 2, 3], [4, 5, 6]), math.sumprod([10, 20, 30], [1.5, 2, True]), math.sumprod([], []))
print(math.sumprod([0.1] * 20, [0.1] * 20), math.sumprod([1e100, 1, -1e100], [1, 1e-3, 1]), math.sumprod([inf, 1.0], [1, 1]))
for q in ([1, 2], [1, 2, 3, 4]):
    try:
        print(math.sumprod([1, 2, 3], q))
    except ValueError as error:
        print(type(error).__name__, error)
