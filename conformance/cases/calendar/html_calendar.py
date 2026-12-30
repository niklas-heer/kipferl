# behaviour: calendar.HTMLCalendar.tables-and-pages
# profiles: full
import calendar


class Marked(calendar.HTMLCalendar):
    cssclasses = ["work"] * 5 + ["free"] * 2
    cssclass_month = "small"

    def formatday(self, day, weekday):
        if day == 5:
            return "<td>five</td>"
        return super().formatday(day, weekday)


print(calendar.HTMLCalendar().formatmonth(2024, 2))
print(Marked(6).formatmonth(2024, 3, withyear=False))
print(calendar.HTMLCalendar().formatyear(2024, 4))
print(calendar.HTMLCalendar().formatyearpage(2024, css=None)[:400])
