# behaviour: math.hypot.any-number-of-coordinates
# behaviour: math.dist.any-iterables
import math

print(math.hypot(), math.hypot(-3), math.hypot(3, 4), math.hypot(1, 2, 2), math.hypot(*range(1, 25)))
print(math.hypot(1e200, 1e200), math.hypot(5e-324, 5e-324), math.hypot(math.nan, math.inf), math.hypot(math.nan, 1.0))
print(math.dist((1, 2), (4, 6)), math.dist([0.5], (2,)), math.dist((), ()), math.dist(iter([1, 2]), (n for n in (4, 6))))
for p, q in (((1, 2), (1,)), (("a",), (1,))):
    try:
        print(math.dist(p, q))
    except (ValueError, TypeError) as error:
        print(type(error).__name__, error)
