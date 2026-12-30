# behaviour: statistics.StatisticsError.is-a-value-error
# behaviour: statistics.mean.reports-empty-data
# behaviour: statistics.stdev.needs-two-values
import statistics as s

print(s.StatisticsError.__mro__[1].__name__, issubclass(s.StatisticsError, ValueError))
calls = {
    "mean": lambda: s.mean([]),
    "mean of text": lambda: s.mean(["1", "2"]),
    "fmean": lambda: s.fmean([]),
    "fmean weights": lambda: s.fmean([1, 2], [1]),
    "fmean zero weights": lambda: s.fmean([1, 2], [0, 0]),
    "geometric_mean": lambda: s.geometric_mean([]),
    "geometric_mean of zero": lambda: s.geometric_mean([1, 0]),
    "geometric_mean of a negative": lambda: s.geometric_mean([1, -2.5]),
    "harmonic_mean": lambda: s.harmonic_mean([]),
    "harmonic_mean of a negative": lambda: s.harmonic_mean([1, -1]),
    "median": lambda: s.median([]),
    "median_low": lambda: s.median_low([]),
    "median_high": lambda: s.median_high([]),
    "median_grouped": lambda: s.median_grouped([]),
    "mode": lambda: s.mode([]),
    "variance": lambda: s.variance([1]),
    "pvariance": lambda: s.pvariance([]),
    "stdev": lambda: s.stdev([2.5]),
    "pstdev": lambda: s.pstdev([]),
}
for name, call in calls.items():
    try:
        print(name, call())
    except Exception as error:
        print(name, type(error).__name__, error.args)
try:
    s.mean([])
except ValueError as error:
    print("caught", type(error).__name__, error)
