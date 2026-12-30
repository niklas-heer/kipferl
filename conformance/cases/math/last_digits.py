# behaviour: math.sin.last-digit-of-the-c-library
# known-failure[musl]: the last digits of sin, cosh and similar functions can differ in Linux release builds
# known-signature[musl]: stdout line 1: expected '0.5984721441039565 2.718281828459045 1.5430806348152437', got '0.5984721441039564 2.718281828459045 1.5430806348152437'
# No atanh here: its last digit in CPython depends on the version of the C library of the system.
import math

print(math.sin(2.5), math.exp(1), math.cosh(1))
