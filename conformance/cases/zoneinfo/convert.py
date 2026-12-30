# behaviour: zoneinfo.ZoneInfo.follows-daylight-saving-rules
from datetime import datetime, timedelta, timezone
from zoneinfo import ZoneInfo

berlin = ZoneInfo("Europe/Berlin")
print(berlin, repr(berlin), berlin.key, ZoneInfo("Europe/Berlin") is berlin)
for moment in (datetime(2024, 1, 15, 12), datetime(2024, 7, 15, 12), datetime(2050, 7, 1), datetime(1910, 1, 1)):
    aware = moment.replace(tzinfo=berlin)
    print(aware, aware.tzname(), aware.dst(), aware.astimezone(timezone.utc))
start = datetime(2024, 3, 30, 12, tzinfo=ZoneInfo("America/New_York"))
print(start.astimezone(berlin), start.astimezone(ZoneInfo("Asia/Kolkata")), start.astimezone(ZoneInfo("UTC")))
print(start.strftime("%Y-%m-%d %H:%M %Z%z"), repr(start), start + timedelta(days=1))
