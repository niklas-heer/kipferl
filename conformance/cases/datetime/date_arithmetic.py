# behaviour: datetime.date.adds-days-and-compares-by-calendar-order
from datetime import date, datetime, timedelta

start = date(2024, 1, 31)
print(start + timedelta(days=30), start - timedelta(weeks=5), timedelta(1) + start)
print(repr(start - date(2023, 1, 31)), (date(2024, 3, 1) - date(2024, 2, 1)).days)
print(start < date(2024, 2, 1), start <= start, start > date(2025, 1, 1), start == date(2024, 1, 31), start != 5)
print(sorted([date(2024, 5, 1), date(2020, 1, 1), start]), max(start, date(1999, 1, 1)))
print({start: "x"}[date(2024, 1, 31)], start == datetime(2024, 1, 31))
for action in (
    lambda: start + 1,
    lambda: start - "1",
    lambda: start < 5,
    lambda: start < datetime(2024, 1, 31),
):
    try:
        action()
    except TypeError as error:
        print(error)
try:
    date.max + timedelta(days=1)
except OverflowError as error:
    print(error)
