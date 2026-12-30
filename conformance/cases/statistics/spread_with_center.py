# behaviour: statistics.variance.takes-a-known-mean
# behaviour: statistics.pstdev.takes-a-known-mean
# behaviour: statistics.variance.adds-up-infinities
import statistics as s

data = [2.75, 1.75, 1.25, 0.25, 0.5, 1.25, 3.5]
mean = s.mean(data)
print(s.variance(data, mean), s.variance(iter(data)), s.pvariance(data, mean), s.stdev(data, mean), s.pstdev(data, 2))
print(s.variance([1, 2, 6], 3), s.pvariance([1, 2, 6], 3), s.stdev([1, 2, 6], 3), s.pstdev([1, 2, 6], 3))
print(s.variance([float("inf"), 1]), s.pvariance([float("nan"), 1]), s.stdev([5, 5, 5]), s.pstdev([7]))
