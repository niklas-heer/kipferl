# behaviour: math.gcd.any-number-of-arguments
# behaviour: math.lcm.any-number-of-arguments
# behaviour: math.isqrt.exact-result
# behaviour: math.comb.values-and-errors
# behaviour: math.perm.values-and-errors
# behaviour: math.factorial.values-and-errors
# behaviour: math.prod.start-value
import math


class Index:
    def __index__(self):
        return 12


print(math.gcd(), math.gcd(-4), math.gcd(12, 18), math.gcd(12, 18, 27), math.gcd(0, 0), math.gcd(Index(), True, 0), math.gcd(8, Index()))
print(math.lcm(), math.lcm(-4), math.lcm(4, 6), math.lcm(4, 6, 9), math.lcm(3, 0), math.lcm(Index(), 8))
print([math.isqrt(n) for n in (0, 1, 3, 4, 24, 25, 26, 2**62, 9223372036854775807, 3037000499**2 - 1, 3037000499**2)])
print([math.comb(10, k) for k in range(12)], math.comb(62, 31), math.comb(2**40, 1))
print([math.perm(6, k) for k in range(8)], math.perm(5), math.perm(5, None))
print([math.factorial(n) for n in (0, 1, 5, 20)], math.factorial(True))
print(math.prod([1, 2, 3]), math.prod([]), math.prod([2, 3], start=2.5), math.prod((0.5, 4)), math.prod([2], start="ab"))
for function, values in (
    (math.isqrt, (-1,)),
    (math.isqrt, (4.0,)),
    (math.comb, (-1, 2)),
    (math.comb, (2, -1)),
    (math.perm, (-3, 2)),
    (math.perm, (3, -2)),
    (math.factorial, (-1,)),
    (math.factorial, (5.0,)),
    (math.gcd, (1.5, 2)),
    (math.lcm, ("a",)),
):
    try:
        print(function(*values))
    except (ValueError, TypeError) as error:
        print(type(error).__name__, error)
