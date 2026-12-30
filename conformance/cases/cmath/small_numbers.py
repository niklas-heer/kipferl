# behaviour: cmath.sinh.keeps-small-numbers
# behaviour: cmath.tanh.keeps-small-numbers
# behaviour: cmath.asinh.keeps-small-numbers
# behaviour: cmath.atanh.keeps-small-numbers
# profiles: full
import cmath

small = 1e-10 + 0j
for result in (cmath.sinh(small), cmath.tanh(small), cmath.asinh(small), cmath.atanh(small)):
    print(f"{result.real:.9e} {result.imag:.1f}")
