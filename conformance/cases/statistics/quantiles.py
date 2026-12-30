# behaviour: statistics.quantiles.cuts-into-groups-of-equal-size
# behaviour: statistics.quantiles.has-an-inclusive-method
# behaviour: statistics.quantiles.reports-wrong-arguments
import statistics

data = [105, 129, 87, 86, 111, 111, 89, 81, 108, 92, 110, 100, 75, 105, 103, 109, 76, 119, 99, 91]
print(statistics.quantiles(data))
print(statistics.quantiles(data, n=10))
print(statistics.quantiles(iter(data), n=5, method="inclusive"))
print(statistics.quantiles([1.5, 2], n=4), statistics.quantiles([1.5, 2], n=4, method="inclusive"), statistics.quantiles([1, 2, 3], n=1))
latency = [i * 1.25 for i in range(1, 201)]
cuts = statistics.quantiles(latency, n=100)
print(len(cuts), cuts[49], cuts[94], cuts[98])
for values, options in (([1], {}), ([], {}), ([1, 2], {"n": 0}), ([1, 2], {"method": "other"})):
    try:
        print(statistics.quantiles(values, **options))
    except Exception as error:
        print(type(error).__name__, error.args)
