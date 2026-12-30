# behaviour: datetime.datetime.isoformat.honours-separator-and-timespec
from datetime import datetime, time, timedelta, timezone

moment = datetime(2024, 5, 6, 7, 8, 9, 12345)
print(moment.isoformat(), str(moment), moment.isoformat(" "), moment.isoformat(sep="_", timespec="seconds"))
for spec in ("auto", "hours", "minutes", "seconds", "milliseconds", "microseconds"):
    print(spec, moment.isoformat(timespec=spec), moment.time().isoformat(timespec=spec))
print(moment.replace(microsecond=0), moment.replace(tzinfo=timezone.utc).isoformat())
print(moment.replace(tzinfo=timezone(timedelta(hours=-3, minutes=-30, seconds=-5))))
print(time(1, 2), repr(time(1, 2, 3, 4)), time(5, tzinfo=timezone.utc))
try:
    moment.isoformat(timespec="days")
except ValueError as error:
    print(error)
