# behaviour: calendar.LocaleTextCalendar.names-of-a-locale
# profiles: full
# known-failure: there are no locales, so LocaleTextCalendar and LocaleHTMLCalendar are missing
# known-signature: AttributeError: module 'calendar' has no attribute 'LocaleTextCalendar'
import calendar

print(calendar.LocaleTextCalendar(locale="C").formatmonth(2024, 2))
