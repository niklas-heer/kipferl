# behaviour: datetime.datetime.takes-year-month-day
# known-failure: datetime() needs hour, minute and second
# known-signature: TypeError: __init__() missing 3 required positional arguments: 'hour', 'minute', and 'second'
from datetime import datetime

moment = datetime(2024, 2, 29)
print(repr(moment), str(moment), moment.isoformat())
print(repr(datetime(2024, 2, 29, 13, 5, 6, 7)), datetime(2024, 2, 29, hour=1) > moment)
try:
    datetime(2023, 2, 29)
except ValueError as error:
    print(type(error).__name__, error.args)
