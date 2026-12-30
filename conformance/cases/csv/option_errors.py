# behaviour: csv.reader.rejects-invalid-options
# behaviour: csv.writer.rejects-invalid-options
import csv
import io

WRONG = [
    {"delimiter": ""}, {"delimiter": ";;"}, {"delimiter": None}, {"delimiter": 1}, {"delimiter": b","},
    {"quotechar": ""}, {"quotechar": "ab"}, {"quotechar": 1}, {"escapechar": "ab"}, {"escapechar": 2},
    {"lineterminator": None}, {"lineterminator": 3}, {"quoting": 9}, {"quoting": -1}, {"quoting": "all"},
    {"quoting": None}, {"quoting": csv.QUOTE_ALL, "quotechar": None}, {"separator": ";"},
]
for options in WRONG:
    for start in (lambda: csv.reader([], **options), lambda: csv.writer(io.StringIO(), **options)):
        try:
            start()
        except TypeError as error:
            print(options, type(error).__name__, error)
try:
    csv.writer(object())
except TypeError as error:
    print(type(error).__name__, error)
