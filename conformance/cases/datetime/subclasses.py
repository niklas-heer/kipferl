# behaviour: datetime.date.subclasses-keep-their-type
from datetime import date, datetime, timedelta, tzinfo


class Day(date):
    def next(self):
        return self + timedelta(days=1)


class Zone(tzinfo):
    def utcoffset(self, moment):
        return timedelta(hours=2 if moment.month == 7 else 1)

    def dst(self, moment):
        return timedelta(hours=1 if moment.month == 7 else 0)

    def tzname(self, moment):
        return "summer" if moment.month == 7 else "winter"


day = Day(2024, 12, 31)
print(repr(day.next()), type(day.next()).__name__, Day.fromisoformat("2024-05-06").next(), day == date(2024, 12, 31))
zone = Zone()
for month in (1, 7):
    moment = datetime(2024, month, 1, 12, tzinfo=zone)
    print(moment, moment.tzname(), moment.dst(), moment.strftime("%Z %z"), moment.timestamp())
try:
    tzinfo().utcoffset(None)
except NotImplementedError as error:
    print(type(error).__name__, error)
