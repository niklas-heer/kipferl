# behaviour: datetime.date.isocalendar.gives-a-tuple
import copy
import datetime
import json

result = datetime.date(2020, 1, 1).isocalendar()
year, week, weekday = result
print(result, isinstance(result, tuple), json.dumps(result), result == (2020, 1, 3), (2020, 1, 3) == result, year, week, weekday)
print(result + (1,), result < (2021,), hash(result) == hash((2020, 1, 3)), result.index(3, 1), result.count(1), result[1:])
print(type(copy.copy(result)).__name__, copy.deepcopy(result))
