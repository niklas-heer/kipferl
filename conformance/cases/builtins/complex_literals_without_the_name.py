# behaviour: builtins.complex.is-not-looked-up-for-literals
# profiles: full
import builtins

kind = complex
complex = "shadowed"
print(2j * 2, type(3j) is kind)
builtins.complex = None
print(3j, type(3j), abs((-4) ** 0.5) == 2.0)
builtins.complex = kind
import cmath

print(cmath.infj, cmath.nanj, cmath.isclose(cmath.exp(1j * cmath.pi), -1))
