# behaviour: builtins.complex.repr-of-whole-parts
# known-failure: whole parts of a complex number print with a decimal point
# known-signature: stdout line 1: expected '(3+2j) 1j (2.5-1j) [(1+0j)] -1j', got '(3.0+2.0j) (0.0+1.0j) (2.5-1.0j) [(1.0+0.0j)] (0.0-1.0j)'
print(3 + 2j, 1j, 2.5 - 1j, [complex(1, 0)], str(complex(0, -1)))
