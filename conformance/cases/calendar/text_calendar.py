# behaviour: calendar.TextCalendar.formats-parts
# profiles: full
import calendar

text = calendar.TextCalendar(calendar.SUNDAY)
print(text.formatmonth(2024, 3, 4, 2))
print(repr(text.formatweek([(1, 0), (0, 1), (22, 2)], 4)), repr(text.formatday(7, 0, 5)))
text.prweek([(1, 0)], 3)
print(repr(text.formatmonthname(2024, 1, 30)), repr(text.formatweekday(2, 9)))
text.pryear(2024, m=6)
