# behaviour: math.atan2.signed-zeros-and-infinities
# behaviour: math.copysign.signed-zeros
# behaviour: math.sqrt.special-values
# behaviour: math.fmod.infinite-divisor
import math

inf, nan = math.inf, math.nan
for function in (math.sqrt, math.exp, math.fabs, math.cbrt, math.asinh, math.tanh, math.erf, math.gamma, math.log1p):
    print([function(value) for value in (0.5 - 0.5, inf, nan) if value != 0 or function is not math.gamma])
print(math.sqrt(-0.0), math.sin(-0.0), math.log1p(-0.0), math.floor(-0.0), math.fabs(-0.0))
for y in (0.0, -0.0):
    print([round(math.atan2(y, x), 12) for x in (0.0, -0.0, 1.0, -1.0, inf, -inf)])
print(round(math.atan2(inf, -inf), 12), round(math.atan2(-inf, inf), 12), math.atan2(nan, 1.0))
print(math.copysign(3, -0.0), math.copysign(-3, 0.0), math.copysign(nan, -1.0), math.copysign(inf, -1))
print(math.fmod(5.5, inf), math.fmod(-5.5, 2), math.fmod(nan, 0.0), math.fmod(-0.0, 1.0))
print(math.pow(1.0, nan), math.pow(nan, 0.0), math.pow(-1.0, inf), math.pow(0.0, inf), math.pow(-inf, 3), math.pow(-inf, -3))
print(math.remainder(5, 2), math.remainder(7, 2), math.remainder(-5, 2), math.remainder(5, inf), math.remainder(-4, 2))
