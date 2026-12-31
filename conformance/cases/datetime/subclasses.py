# behaviour: datetime.date.subclasses-keep-their-type
# known-failure: str() and timestamp() ask a tzinfo in another order: utcoffset() again where CPython calls dst()
# known-signature: the output matches, but Kipferl takes another path: step 9 is line 15, function dst in CPython and line 12, function utcoffset in Kipferl
# known-about: datetime.datetime.timestamp, datetime.datetime.__str__
# known-when: you write a tzinfo class that counts or prints its calls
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
