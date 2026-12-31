# behaviour: calendar.IllegalMonthError.is-an-index-error-too
# profiles: full
# known-failure: IllegalMonthError is only a ValueError, because classes cannot have two bases
# known-signature: stdout line 1: expected 'bad month number 13; must be 1-12 True', got 'bad month number 13; must be 1-12 False'
# known-when: an except clause, isinstance() or issubclass() names IndexError for this class
import calendar

print(calendar.IllegalMonthError(13), issubclass(calendar.IllegalMonthError, IndexError))
