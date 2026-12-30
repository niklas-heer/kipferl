# behaviour: builtins.float.is_integer.tells-whether-a-fraction-is-left
# behaviour: builtins.float.as_integer_ratio.gives-the-exact-fraction
# behaviour: builtins.float.conjugate.gives-the-number
# behaviour: builtins.float.real.is-the-number
# behaviour: builtins.float.imag.is-zero
numbers = [2.5, -0.5, 0.0, -0.0, 3.0, 100.0, 0.1, -1.75, 1e15, float("inf"), float("-inf"), float("nan")]
for number in numbers:
    print(number, number.is_integer(), number.conjugate(), number.real, number.imag, number.__bool__(), number.__float__(), number.__pos__())
    for method in (number.as_integer_ratio, number.__int__, number.__trunc__, number.__floor__, number.__ceil__, number.__round__):
        try:
            print(method())
        except (ValueError, OverflowError) as error:
            print(type(error).__name__, error)
print((2.675).__round__(2), (1234.5).__round__(-2), float.is_integer(2.0))
