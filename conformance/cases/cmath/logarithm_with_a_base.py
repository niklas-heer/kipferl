# behaviour: cmath.log10.divides-the-angle-too
# behaviour: cmath.log.takes-a-base
# known-failure: log10() and log() with a base divide only the real part, so the imaginary part is wrong
# known-about: cmath.log10, cmath.log
# known-signature: stdout line 1: expected '-1 0.000000 1.364376', got '-1 0.000000 3.141593'
import cmath

for number in (-1, 1j, 3 - 4j):
    for result in (cmath.log10(number), cmath.log(number, 2), cmath.log(number)):
        print(number, f"{result.real:.6f} {result.imag:.6f}")
