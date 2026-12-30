# behaviour: statistics.fmean.takes-weights-and-iterators
# behaviour: statistics.geometric_mean.rounds-like-cpython
# behaviour: statistics.harmonic_mean.takes-weights
# behaviour: statistics.mode.returns-the-first-of-the-most-common
# behaviour: statistics.multimode.keeps-the-order-of-the-data
# behaviour: statistics.median_grouped.interpolates-within-the-class
import statistics as s

print(s.fmean([1, 2, 4]), s.fmean(iter([0.1] * 10)), s.fmean([80, 90, 70.5], weights=[1, 2, 0.5]), s.fmean([1e16, 1, -1e16]))
print(s.geometric_mean([54, 24, 36]), s.geometric_mean([0.5, 2.25]), s.geometric_mean(range(1, 8)))
print(s.harmonic_mean([40, 60]), s.harmonic_mean([40, 60], weights=[5, 30]), s.harmonic_mean([3]), s.harmonic_mean([0, 1]))
print(s.mode("abracadabra"), s.mode([3, 1, 1, 3]), s.mode(iter([None, None, 2])), s.mode(list(range(300))))
print(s.multimode("aabbbbccddddeeffffgg"), s.multimode([]), s.multimode(["x"]), s.multimode([2, 1, 1, 2]))
print(s.median_grouped([52, 52, 53, 54]), s.median_grouped([1, 3, 3, 5, 7]), s.median_grouped([1, 3, 3, 5, 7], interval=2), s.median_grouped([4]))
print(s.mean(x * x for x in range(5)), s.median({5, 1, 3}), s.median(["b", "a", "c"]), s.median_low(iter([4, 2])))
