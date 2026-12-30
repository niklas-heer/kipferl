# behaviour: calendar.month.text-of-a-month
# profiles: full
import calendar

print(calendar.month(2024, 2))
print(calendar.month(2024, 9, w=4, l=2))
calendar.prmonth(1900, 2)
for month in (0, 13):
    try:
        print(calendar.month(2024, month))
    except ValueError as error:
        print(type(error).__name__, error, error.month)
