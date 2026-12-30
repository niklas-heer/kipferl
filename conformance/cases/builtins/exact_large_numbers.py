# behaviour: syntax.Compare.exact-for-large-numbers
import math

large = 2**53 + 1
print(large == 2.0**53, large > 2.0**53, 2.0**53 < large, large != 2.0**53, 9223372036854775807 < 2.0**63, -(2**62) - 1 < -(2.0**62))
print((2**62 + 1) / 3, (2**62 + 1) / (2**53 + 1), 7 / (2**60 + 1), -(2**61 + 1) / 7, 0 / -large)
print(math.trunc(large), math.floor(large), math.ceil(2**62 + 1), float("inf") > large, float("nan") == large)
