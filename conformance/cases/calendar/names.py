# behaviour: calendar.month_name.names-as-a-sequence
# behaviour: calendar.day_name.names-as-a-sequence
# profiles: full
import calendar

print(list(calendar.month_name), list(calendar.month_abbr))
print(list(calendar.day_name), list(calendar.day_abbr))
print(calendar.month_name[2:4], calendar.day_name[-1], len(calendar.month_abbr), len(calendar.day_name))
print({name.lower(): number for number, name in enumerate(calendar.month_abbr) if name})
print("March" in calendar.month_name, max(calendar.day_name, key=len))
for names, index in ((calendar.month_name, 13), (calendar.day_name, 7)):
    try:
        print(names[index])
    except IndexError as error:
        print(type(error).__name__)
