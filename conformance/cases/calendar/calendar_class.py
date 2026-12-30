# behaviour: calendar.Calendar.iterates-days-and-weeks
# profiles: full
import calendar

weeks = calendar.Calendar(firstweekday=6)
print(list(weeks.iterweekdays()), weeks.firstweekday)
print([str(day) for day in weeks.itermonthdates(2024, 2)][:6])
print(list(weeks.itermonthdays(2024, 2))[:8], list(weeks.itermonthdays2(2024, 2))[:6])
print(list(weeks.itermonthdays3(2024, 12))[-6:], list(weeks.itermonthdays4(2024, 1))[:3])
print(weeks.monthdatescalendar(2024, 2)[-1][-1], weeks.monthdays2calendar(2024, 2)[0], weeks.monthdayscalendar(2024, 2))
print(len(weeks.yeardatescalendar(2024)), weeks.yeardayscalendar(2024, 6)[1][5][0], weeks.yeardays2calendar(2024)[0][0][0])
