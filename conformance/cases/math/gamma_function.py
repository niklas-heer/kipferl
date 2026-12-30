# behaviour: math.gamma.known-values
# behaviour: math.lgamma.known-values
# behaviour: math.erf.known-values
# behaviour: math.erfc.known-values
import math

print([math.gamma(n) for n in range(1, 12)], math.gamma(math.inf), math.gamma(-200.5))
print([round(math.gamma(x), 10) for x in (0.5, 1.5, -0.5, -1.5, 5.25)], math.isclose(math.gamma(171.5), 9.483367566824795e307, rel_tol=1e-12))
print([round(math.lgamma(x), 10) for x in (0.5, 1, 2, 3, 10.5, 1000, -0.5)], math.lgamma(-math.inf))
print([round(math.erf(x), 12) for x in (0, 0.5, -1, 30)], [round(math.erfc(x), 12) for x in (0, 0.5, -1, 30)])
