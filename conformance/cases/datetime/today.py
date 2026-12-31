# behaviour: datetime.date.today.is-the-day-of-the-clock
from datetime import date, datetime

before = datetime.now()
today = date.today()
after = datetime.now()
print(type(today).__name__, before.date() <= today <= after.date(), (after.date() - today).days in range(2), today.isoformat() == str(today))
