# behaviour: math.sqrt.domain-error
# behaviour: math.acos.domain-error
# behaviour: math.exp.range-error
# behaviour: math.pow.domain-and-range-error
# behaviour: math.fmod.domain-error
import math


def show(label, function, *values):
    try:
        print(label, function(*values))
    except (ValueError, OverflowError) as error:
        print(label, type(error).__name__, error)


show("sqrt", math.sqrt, -1)
show("sqrt", math.sqrt, float("-inf"))
show("acos", math.acos, 1.5)
show("asin", math.asin, -2)
show("acosh", math.acosh, 0.5)
show("acosh", math.acosh, -179739.0)
show("atanh", math.atanh, 1)
show("sin", math.sin, float("inf"))
show("log1p", math.log1p, -1)
show("exp", math.exp, 1000)
show("exp2", math.exp2, 5000)
show("expm1", math.expm1, 1000)
show("cosh", math.cosh, 1000)
show("sinh", math.sinh, -1000)
show("pow", math.pow, 0.0, -1)
show("pow", math.pow, -8.0, 0.5)
show("pow", math.pow, 10.0, 400)
show("fmod", math.fmod, 1.0, 0.0)
show("fmod", math.fmod, float("inf"), 2.0)
show("remainder", math.remainder, 1.0, 0.0)
show("ldexp", math.ldexp, 1.0, 5000)
show("gamma", math.gamma, 0.0)
show("gamma", math.gamma, 200.0)
show("lgamma", math.lgamma, -3.0)
