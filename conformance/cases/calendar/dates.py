# behaviour: calendar.monthrange.first-weekday-and-length
# behaviour: calendar.timegm.seconds-since-1970
# profiles: full
import calendar
import datetime

print(calendar.monthrange(2024, 2), calendar.monthrange(1900, 2), calendar.monthrange(2023, 12))
print(calendar.weekday(2024, 5, 17), calendar.weekday(12024, 1, 1), calendar.monthcalendar(2024, 2))
print(calendar.isleap(1900), calendar.isleap(2000), calendar.isleap(2024), calendar.leapdays(1900, 2025))
print(calendar.timegm((2024, 2, 29, 12, 30, 15)))
print(calendar.timegm(datetime.datetime(1969, 12, 31, 23, 59, 59).timetuple()))
try:
    print(calendar.weekday(2024, 2, 30))
except ValueError as error:
    print(type(error).__name__, error.args)
