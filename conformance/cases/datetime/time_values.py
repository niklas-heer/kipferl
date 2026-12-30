# behaviour: datetime.time.holds-a-time-of-day
from datetime import time, timedelta, timezone

noon = time(12)
print(repr(noon), noon, noon.replace(minute=5, second=6), repr(time(1, 2, 3, tzinfo=timezone.utc)))
print(noon > time(11, 59), noon == time(12, 0), noon == 12, sorted([noon, time(6)]), hash(noon) == hash(time(12)))
print(noon.hour, noon.minute, noon.second, noon.microsecond, noon.tzinfo, noon.fold, time.min, time.max)
early = time(1, tzinfo=timezone(timedelta(hours=2)))
print(early < time(1, tzinfo=timezone.utc), early == time(1), f"{noon:%H.%M}", noon.isoformat("minutes"))
for action in (lambda: noon < 5, lambda: noon - time(1), lambda: early < noon):
    try:
        action()
    except TypeError as error:
        print(error)
