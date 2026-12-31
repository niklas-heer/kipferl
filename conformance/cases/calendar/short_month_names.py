# behaviour: calendar.month_abbr.starts-with-an-empty-name
# profiles: full
import calendar

print(list(calendar.month_abbr), len(calendar.month_abbr), calendar.month_abbr[12], calendar.month_abbr[1:3], repr(calendar.month_abbr[0]))
print({name: number for number, name in enumerate(calendar.month_abbr) if name}["Mar"])
try:
    calendar.month_abbr[13]
except IndexError as error:
    print(type(error).__name__)
