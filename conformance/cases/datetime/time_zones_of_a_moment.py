# behaviour: datetime.timezone.utc.is-the-zone-without-an-offset
# behaviour: datetime.datetime.astimezone.keeps-the-moment-and-moves-the-clock
# behaviour: datetime.time.min.is-midnight
from datetime import datetime, time, timedelta, timezone

noon = datetime(2024, 7, 1, 12, tzinfo=timezone.utc)
print(noon, repr(noon.tzinfo), timezone.utc.utcoffset(None), timezone.utc.tzname(None), timezone.utc == timezone(timedelta(0)))
east = timezone(timedelta(hours=5, minutes=30), "IST")
there = noon.astimezone(east)
print(there, there == noon, there.tzname(), there - noon, there.astimezone(timezone.utc))
print(noon.astimezone(timezone(-timedelta(hours=13))).isoformat())
print(datetime(2024, 1, 1).astimezone(), datetime(2024, 1, 1).astimezone(east))
print(repr(time.min), time.min.isoformat(), time.min < time(0, 0, 1), bool(time.min), time.min == time())
try:
    noon < datetime(2024, 1, 1)
except TypeError as error:
    print(error)
