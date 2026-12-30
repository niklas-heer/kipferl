# behaviour: cmath.sinh.keeps-small-numbers
# behaviour: cmath.tanh.keeps-small-numbers
# behaviour: cmath.asinh.keeps-small-numbers
# behaviour: cmath.atanh.keeps-small-numbers
# known-failure: these functions subtract two numbers that are almost equal, so a small number keeps only half of its digits
# known-about: cmath.sinh, cmath.tanh, cmath.asinh, cmath.atanh
# known-signature: stdout line 1: expected '1.000000000e-10 0.0', got '1.000000083e-10 0.0'
import cmath

small = 1e-10 + 0j
for result in (cmath.sinh(small), cmath.tanh(small), cmath.asinh(small), cmath.atanh(small)):
    print(f"{result.real:.9e} {result.imag:.1f}")
