# behaviour: builtins.int.real.is-the-number
# behaviour: builtins.int.imag.is-zero
# behaviour: builtins.int.numerator.is-the-number
# behaviour: builtins.int.denominator.is-one
for number in (5, -5, 0, 2**62, True, False):
    print(number.real, number.imag, number.numerator, number.denominator)
