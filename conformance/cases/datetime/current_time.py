# behaviour: datetime.datetime.now.returns-the-current-moment
import time
from datetime import date, datetime, timedelta, timezone

before = time.time()
moment = datetime.now(timezone.utc)
after = time.time()
print(before - 0.001 <= moment.timestamp() <= after + 0.001, moment.tzinfo, type(moment) is datetime)
naive = datetime.now()
print(naive.tzinfo, abs(naive.timestamp() - after) < 5, abs(datetime.today() - naive) < timedelta(seconds=5))
print(type(date.today()) is date, date.today() - naive.date() <= timedelta(days=1))
print(datetime.now(tz=timezone.utc).utcoffset(), datetime.now().astimezone().utcoffset() is not None)
