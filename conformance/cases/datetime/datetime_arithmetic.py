# behaviour: datetime.datetime.adds-subtracts-and-orders
from datetime import date, datetime, time, timedelta

start = datetime(2024, 2, 28, 23, 30)
print(start + timedelta(hours=1), start - timedelta(days=60, seconds=1), timedelta(minutes=30) + start)
print(repr(datetime(2024, 3, 1) - start), (start - datetime(2020, 1, 1)).total_seconds())
print(start < start + timedelta(microseconds=1), max(start, datetime(2025, 1, 1)), start == datetime(2024, 2, 28, 23, 30))
print(repr(start.replace(minute=0, month=1)), start.date(), start.time(), repr(datetime.combine(date(2020, 1, 2), time(3, 4))))
print(sorted([start, start - timedelta(1)])[0], isinstance(start, date), start.weekday(), start.ctime())
print(datetime.min, datetime.max, datetime.resolution, repr(datetime(2024, 1, 1)), repr(datetime(2024, 1, 1, 0, 0, 5)))
for action in (lambda: start + 5, lambda: start < 5, lambda: start < date(2024, 1, 1), lambda: start - date(2024, 1, 1)):
    try:
        action()
    except TypeError as error:
        print(error)
for arguments in ((2024, 1, 1, 24), (2024, 1, 1, 0, 60), (2024, 1, 1, 0, 0, 60), (2024, 1, 1, 0, 0, 0, 1_000_000)):
    try:
        datetime(*arguments)
    except ValueError as error:
        print(error)
