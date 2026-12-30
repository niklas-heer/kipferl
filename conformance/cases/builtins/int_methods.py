# behaviour: builtins.int.as_integer_ratio.gives-the-number-over-one
# behaviour: builtins.int.bit_length.leaves-out-the-sign
# behaviour: builtins.int.bit_count.counts-the-ones-of-the-absolute-value
# behaviour: builtins.int.conjugate.gives-the-number
# behaviour: builtins.int.is_integer.is-always-true
import math

for number in (5, -5, 0, 255, 2**62, -(2**62), True, False):
    print(number.as_integer_ratio(), number.bit_length(), number.bit_count(), number.conjugate(), number.is_integer())
    print(number.__index__(), number.__int__(), number.__float__(), number.__bool__(), number.__trunc__())
    print(number.__floor__(), number.__ceil__(), number.__pos__(), number.__neg__(), number.__abs__(), number.__round__(-1))
    print(math.trunc(number), math.floor(number), math.ceil(number), -number, abs(number))
print(int.bit_length(-9), int.is_integer(5), True.bit_count())
for call in (lambda: (5).bit_length(1), lambda: (5).is_integer(1), lambda: (5).conjugate(1)):
    try:
        print(call())
    except (TypeError, AttributeError) as error:
        print(type(error).__name__)
