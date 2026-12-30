# behaviour: datetime.date.isocalendar.numbers-weeks-like-iso-8601
from datetime import date

for day in (date(2024, 12, 30), date(2021, 1, 3), date(2020, 12, 31), date(2024, 1, 1)):
    week = day.isocalendar()
    print(week, week.year, week.week, week.weekday, week[1], tuple(week))
year, number, _ = date(2023, 7, 14).isocalendar()
print("%d-W%02d" % (year, number), date(2023, 7, 14).isocalendar() == (2023, 28, 5))
print(date.fromisocalendar(2020, 53, 7), date.fromisocalendar(2024, 1, 1))
for arguments in ((2021, 53, 1), (2021, 1, 8), (0, 1, 1)):
    try:
        date.fromisocalendar(*arguments)
    except ValueError as error:
        print(error)
