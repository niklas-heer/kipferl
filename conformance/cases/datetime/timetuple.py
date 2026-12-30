# behaviour: datetime.datetime.timetuple.gives-a-struct-time
import time
from datetime import date, datetime, timedelta, timezone

moment = datetime(2024, 2, 29, 13, 5, 9, tzinfo=timezone(timedelta(hours=2)))
print(moment.timetuple(), moment.utctimetuple(), date(2024, 12, 31).timetuple())
print(moment.timetuple().tm_yday, moment.timetuple().tm_isdst, tuple(moment.utctimetuple()), moment.timetuple()[:3])
print(time.strftime("%Y-%m-%d %H:%M", moment.utctimetuple()), time.mktime(datetime(2024, 1, 1).timetuple()), time.asctime(moment.timetuple()))
