# behaviour: datetime.datetime.fromtimestamp.converts-both-ways-in-utc
from datetime import date, datetime, timezone

for seconds in (0, 1700000000, 1700000000.123456, -1.5, 1.9999999):
    moment = datetime.fromtimestamp(seconds, timezone.utc)
    print(repr(moment), moment.timestamp())
print(datetime.fromtimestamp(86400 * 365, tz=timezone.utc).date())
local = datetime(2024, 7, 1, 12, 30)
print(datetime.fromtimestamp(local.timestamp()) == local, date.fromtimestamp(local.timestamp()))
print(local.astimezone().timestamp() == local.timestamp(), local.astimezone(timezone.utc).tzinfo)
try:
    datetime.fromtimestamp(float("nan"))
except ValueError as error:
    print(error)
