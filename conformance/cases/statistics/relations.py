# behaviour: statistics.correlation.supports-ranks
# behaviour: statistics.covariance.checks-the-lengths
# behaviour: statistics.linear_regression.returns-slope-and-intercept
import statistics as s

hours = [1, 2, 3.5, 4, 6, 7.25]
marks = [52, 55, 61, 60, 74, 88]
print(s.covariance(hours, marks), s.correlation(hours, marks), s.correlation(hours, marks, method="ranked"))
line = s.linear_regression(hours, marks)
print(line, line.slope, line.intercept, tuple(line) == (line.slope, line.intercept))
print(s.linear_regression(hours, marks, proportional=True))
print(s.correlation([1, 2, 3], [9, 4, 1]), s.correlation([1, 2, 2, 5], [3, 1, 1, 7], method="ranked"))
for call in (
    lambda: s.covariance([1, 2], [1]),
    lambda: s.covariance([1], [1]),
    lambda: s.correlation([1, 1], [1, 2]),
    lambda: s.correlation([1, 2], [1, 2], method="other"),
    lambda: s.linear_regression([3, 3], [1, 2]),
):
    try:
        print(call())
    except Exception as error:
        print(type(error).__name__, error.args)
