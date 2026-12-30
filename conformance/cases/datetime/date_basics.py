# behaviour: datetime.date.validates-prints-and-names-days
from datetime import date

day = date(2024, 2, 29)
print(repr(day), str(day), f"{day}", day.isoformat(), day.ctime())
print(day.year, day.month, day.day, day.weekday(), day.isoweekday(), day.toordinal())
print(date.fromordinal(738945), date.min, date.max, date.resolution)
print(repr(day.replace(year=2025, day=1)), day.replace(month=12), hash(day) == hash(date(2024, 2, 29)))
for arguments in ((2023, 2, 29), (2024, 13, 1), (0, 1, 1), (10000, 1, 1)):
    try:
        date(*arguments)
    except ValueError as error:
        print(error)
for arguments in ((2024,), ("2024", 1, 1), (2024.0, 1, 1)):
    try:
        date(*arguments)
    except TypeError as error:
        print(error)
