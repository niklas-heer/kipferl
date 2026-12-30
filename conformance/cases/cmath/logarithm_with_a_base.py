# behaviour: cmath.log10.divides-the-angle-too
# behaviour: cmath.log.takes-a-base
# profiles: full
import cmath

for number in (-1, 1j, 3 - 4j):
    for result in (cmath.log10(number), cmath.log(number, 2), cmath.log(number)):
        print(number, f"{result.real:.6f} {result.imag:.6f}")
