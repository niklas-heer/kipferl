# behaviour: datetime.date.fromisoformat.reads-a-day
# behaviour: datetime.date.isoformat.writes-four-digit-years
# behaviour: datetime.datetime.replace.changes-single-parts
# behaviour: datetime.datetime.date.drops-the-time
# behaviour: datetime.datetime.combine.joins-a-day-and-a-time
# behaviour: datetime.datetime.isoweekday.counts-from-monday
# behaviour: datetime.datetime.day.is-a-number
# behaviour: datetime.timedelta.total_seconds.counts-days-and-fractions
from datetime import date, datetime, time, timedelta

for text in ("2024-02-29", "0001-01-01", "20240131", "2024-W01-1", "2023-02-29", "24-1-1", ""):
    try:
        day = date.fromisoformat(text)
        print(repr(day), day.isoformat())
    except ValueError as error:
        print(type(error).__name__, error)
print(date(5, 1, 2).isoformat(), str(date(2024, 12, 31)))
moment = datetime(2024, 2, 29, 13, 5, 6, 789)
print(moment.replace(day=1, hour=0), moment.replace(microsecond=0), moment.replace(2023, 3) == moment, moment)
try:
    moment.replace(year=2023)
except ValueError as error:
    print(error)
print(repr(moment.date()), moment.date() == date(2024, 2, 29), moment.day + 1, moment.isoweekday(), datetime(2024, 3, 3).isoweekday())
print(datetime.combine(date(2024, 1, 2), time(3, 4)), repr(datetime.combine(moment, time.min)), datetime.combine(moment.date(), time.max))
print(timedelta(days=1, seconds=2, microseconds=3).total_seconds(), timedelta(-1).total_seconds(), timedelta(milliseconds=1500).total_seconds(), timedelta().total_seconds())
