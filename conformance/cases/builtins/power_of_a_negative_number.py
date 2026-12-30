# behaviour: builtins.pow.root-of-a-negative-number-is-complex
# behaviour: math.pow.refuses-a-root-of-a-negative-number
import math

print((-2) ** 1.5, (-8) ** (1 / 3), (-2.5) ** -0.5)
print(pow(-8, 1 / 3), pow(-4.0, 0.5))
value = -4
value **= 0.5
print(value, type(value))
print((-2) ** 2.0, (-2) ** -1, (-0.0) ** 0.5, (-2) ** float("inf"))

for name, power in (("**", lambda: (-1e300) ** 1.5), ("math", lambda: math.pow(-2, 1.5))):
    try:
        print(power())
    except (ValueError, OverflowError) as error:
        print(name, type(error).__name__, error)
