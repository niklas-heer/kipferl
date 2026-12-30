# behaviour: datetime.datetime.strftime.fills-every-directive
from datetime import date, datetime, time, timedelta, timezone

moment = datetime(2024, 2, 9, 15, 4, 5, 678)
for directive in "aAbBcdfHIjmMpSUwWxXyYGuV%":
    print(directive, repr(moment.strftime("%" + directive)))
print(moment.strftime("%Y-%m-%dT%H:%M:%S.%f"), moment.strftime("[%z|%Z]"), f"{moment:%d.%m.%y %H Uhr}")
aware = moment.replace(tzinfo=timezone(timedelta(hours=5, minutes=30), "IST"))
print(aware.strftime("%H:%M %z %:z %Z"), date(5, 1, 2).strftime("%Y/%m/%d %H"), time(9, 5).strftime("%I:%M %p"))
print("{:%A}, {:%B}".format(date(2024, 12, 25), moment), format(moment, ""), moment.strftime("äöü 100%%"))
