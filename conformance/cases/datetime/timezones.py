# behaviour: datetime.timezone.converts-between-fixed-offsets
import datetime as module
from datetime import datetime, timedelta, timezone

berlin = timezone(timedelta(hours=2), "CEST")
other = timezone(timedelta(hours=-3, minutes=-30))
print(repr(berlin), str(berlin), repr(other), other, repr(timezone.utc), timezone.utc, module.UTC is timezone.utc)
moment = datetime(2024, 5, 6, 23, 30, tzinfo=timezone.utc)
print(moment.astimezone(berlin), repr(moment.astimezone(other)), moment.tzname(), moment.astimezone(berlin).tzname())
print(moment == moment.astimezone(berlin), moment - moment.astimezone(other), hash(moment) == hash(moment.astimezone(other)))
print(moment.utcoffset(), moment.dst(), berlin.utcoffset(None), berlin.dst(None), timezone(timedelta(0)) is timezone.utc)
print(moment.replace(tzinfo=None), moment.astimezone(berlin).date(), moment.timetz(), moment.time())
naive = datetime(2024, 5, 6)
print(naive == moment, naive != moment)
for action in (lambda: naive < moment, lambda: naive - moment, lambda: timezone(5), lambda: moment.replace(tzinfo="UTC")):
    try:
        action()
    except TypeError as error:
        print(error)
try:
    timezone(timedelta(hours=24))
except ValueError as error:
    print(error)
