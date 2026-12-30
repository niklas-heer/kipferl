# behaviour: statistics.NormalDist.has-density-and-quantiles
# behaviour: statistics.NormalDist.supports-arithmetic
# behaviour: statistics.NormalDist.draws-repeatable-samples
import statistics

NormalDist = statistics.NormalDist
heights = NormalDist(100, 15)
other = NormalDist(80, 10.5)
print(heights, heights.mean, heights.median, heights.mode, heights.stdev, heights.variance)
print(heights.pdf(110), heights.cdf(110), heights.inv_cdf(0.3), heights.inv_cdf(0.999999), heights.zscore(120))
print(heights.quantiles(), heights.overlap(other), heights.overlap(NormalDist(90, 15)))
print(heights + other, heights - other, heights * 2, heights / 4, -heights, 5 - heights, heights + 1)
print(heights == NormalDist(100, 15), heights == other, hash(heights) == hash(NormalDist(100, 15)), NormalDist())
print(NormalDist.from_samples([1, 2, 4, 5.5]))
print(heights.samples(3, seed=5))
for call in (lambda: NormalDist(1, -1), lambda: heights.inv_cdf(1), lambda: NormalDist(1, 0).cdf(1), lambda: NormalDist.from_samples([1])):
    try:
        print(call())
    except Exception as error:
        print(type(error).__name__, error.args)
