# behaviour: statistics.geometric_mean.rounds-like-cpython
# known-failure[musl]: the last digits of sin, exp and similar functions can differ in Linux release builds
# known-signature[musl]: stdout line 1: expected '36.000000000000014 1.0606601717798212 3.3800151591412964', got '36.000000000000014 1.0606601717798214 3.3800151591412964'
import statistics as s

print(s.geometric_mean([54, 24, 36]), s.geometric_mean([0.5, 2.25]), s.geometric_mean(range(1, 8)))
