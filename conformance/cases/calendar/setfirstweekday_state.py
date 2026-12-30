# behaviour: calendar.setfirstweekday.changes-later-calendars
# profiles: full
import calendar

print(calendar.firstweekday(), calendar.weekheader(3), repr(calendar.weekheader(10)))
calendar.setfirstweekday(calendar.SUNDAY)
print(repr(calendar.firstweekday()), calendar.weekheader(2), calendar.monthcalendar(2024, 9)[0])
print(calendar.month(2024, 9))
try:
    calendar.setfirstweekday(7)
except calendar.IllegalWeekdayError as error:
    print(type(error).__name__, error, isinstance(error, ValueError))
