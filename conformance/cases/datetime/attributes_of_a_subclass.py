# behaviour: datetime.date.a-subclass-can-use-any-attribute
# A subclass of a date or time can have attributes and methods with short names of
# its own. They do not change the date.
import datetime
import zoneinfo


class Holiday(datetime.date):
    def __new__(cls, name, *parts):
        self = super().__new__(cls, *parts)
        self._day = name
        self._year = self._ordinal = self._month = None
        return self

    def _difference(self, other):
        return ("mine", other)

    def _order(self, other):
        return ("mine", other)


day = Holiday("rest", 2024, 5, 1)
print(day._day, day.day, day.isoformat(), day.weekday(), day - datetime.date(2024, 4, 30))
print(day._difference(1), day._order(2))
print(day == datetime.date(2024, 5, 1), day < datetime.date(2024, 5, 2), hash(day) == hash(datetime.date(2024, 5, 1)))


class Meeting(datetime.datetime):
    def __init__(self, *parts, **options):
        self._hour = self._minute = self._stamp = self._tzinfo = self._fold = "mine"


meeting = Meeting(2024, 5, 1, 9, 30, tzinfo=datetime.timezone.utc)
print(meeting._hour, meeting.hour, meeting.isoformat(), meeting.timestamp())
print(meeting + datetime.timedelta(hours=1))


class Alarm(datetime.time):
    def __init__(self, *parts):
        self._hour = self._micros = self._second = "mine"


alarm = Alarm(7, 15)
print(alarm._hour, alarm.hour, alarm, alarm < datetime.time(8))


class Shift(datetime.timedelta):
    def __init__(self, *parts):
        self._days = self._seconds = self._state = "mine"


shift = Shift(1, 30)
print(shift._days, shift.days, shift, shift * 2, shift.total_seconds())


class Zone(zoneinfo.ZoneInfo):
    def __init__(self, key):
        self._key = self._zone = self._fixed = self._last = "mine"


zone = Zone("Europe/Vienna")
print(zone._key, zone.key, zone, datetime.datetime(2024, 7, 1, tzinfo=zone).utcoffset())
