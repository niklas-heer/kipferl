# behaviour: os.terminal_size.index.takes-a-part-to-search
# behaviour: os.stat_result.index.takes-a-part-to-search
# behaviour: os.stat_result.makes-a-result-from-numbers
import os

size = os.terminal_size((5, 5))
result = os.stat_result(range(10))
print(size.index(5), size.index(5, 1), size.index(5, -1), result.index(7, 2, 9), result.index(3, -9))
for search in (lambda: size.index(5, 2), lambda: size.index(5, 0, 0), lambda: result.index(3, 4), lambda: result.index(3, 0, 3)):
    try:
        print(search())
    except ValueError as error:
        print(error)
print(result, result.st_atime, result.st_mtime, result.st_mtime_ns)
print(os.stat_result(range(12)).st_atime, os.stat_result(range(10), {"st_atime": 2.5}).st_atime)
for make in (lambda: os.stat_result((1, 2)), lambda: os.stat_result(range(30)), lambda: os.terminal_size((1, 2, 3)), lambda: os.terminal_size(5)):
    try:
        print(make())
    except TypeError as error:
        print(error)
