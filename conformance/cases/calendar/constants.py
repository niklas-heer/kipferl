# behaviour: calendar.Month.members-and-module-constants
# behaviour: calendar.Day.members-and-module-constants
# profiles: full
import calendar

print(repr(calendar.JANUARY), calendar.Month.MAY, calendar.Month(3).name, calendar.FEBRUARY + 1, len(calendar.Month))
print(repr(calendar.SUNDAY), calendar.Day.MONDAY, [day.name for day in calendar.Day], calendar.MONDAY == 0)
