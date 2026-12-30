# behaviour: statistics.mean.keeps-integers-exact
# behaviour: statistics.median.returns-the-samples-type
# behaviour: statistics.stdev.rounds-once
import statistics as s

large = 9007199254740993
print(s.mean([1, 2, 3]), s.mean([1, 2]), s.mean((1.5, 2.5)), s.mean([large, large]), s.mean([1, 2.0, 3]))
print(s.mean([1e16, 1, -1e16]), s.mean([0.1] * 10), s.mean([1.7e308, 1.7e308]), s.mean([1e50, 1, -1e50]))
print(s.mean([float("inf"), 1]), s.mean([float("nan"), 1]))
print(s.median([3, 1, 2]), s.median([4, 1, 2, 3]), s.median([1, 2.5]), s.median([large]), s.median(list(range(1001))))
print(s.median_low([1, 2, 3, 4]), s.median_high([1, 2, 3, 4]), s.median_low([1.5, 2]))
print(s.variance([1, 2, 3]), s.pvariance([1, 2, 3]), s.variance([1, 2, 3, 4]), s.pvariance([7]), s.pvariance([1.5]))
for data in ([1, 2, 3], [1, 2, 3, 4], [0.1, 0.2, 0.4], [1e10 + 0.1, 1e10 + 0.2, 1e10 + 0.4], [2, 2.5, 100], [1234567, 1, 5]):
    print(s.variance(data), s.pvariance(data), s.stdev(data), s.pstdev(data))
