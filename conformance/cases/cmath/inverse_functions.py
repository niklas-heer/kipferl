# behaviour: cmath.acos.gives-the-principal-value
# behaviour: cmath.acosh.gives-the-principal-value
# behaviour: cmath.asin.keeps-large-numbers
# behaviour: cmath.atan.gives-the-principal-value
# known-failure: these functions use formulas from a textbook, which give another sign or lose all digits for some numbers
# known-about: cmath.acos, cmath.acosh, cmath.asin, cmath.atan
# known-signature: stdout line 1: expected '0.936812 2.305509', got '-0.936812 -2.305509'
import cmath

for result in (cmath.acos(3 - 4j), cmath.acosh(-2 + 1e-9j), cmath.asin(1e8 + 1e8j), cmath.atan(200j), cmath.acos(0.5 + 0.5j), cmath.atan(1 + 1j)):
    print(f"{result.real:.6f} {result.imag:.6f}")
