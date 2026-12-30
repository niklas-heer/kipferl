# behaviour: zoneinfo.ZoneInfo.marks-the-repeated-hour-with-fold
from datetime import datetime, timedelta, timezone
from zoneinfo import ZoneInfo

berlin = ZoneInfo("Europe/Berlin")
start = datetime(2024, 10, 26, 23, 30, tzinfo=timezone.utc)
for hour in range(4):
    local = (start + timedelta(hours=hour)).astimezone(berlin)
    print(local, local.fold, local.tzname(), local.astimezone(timezone.utc) == start + timedelta(hours=hour))
early = datetime(2024, 10, 27, 2, 30, tzinfo=berlin)
late = early.replace(fold=1)
print(repr(late), late.utcoffset(), early.utcoffset(), late.timestamp() - early.timestamp())
skipped = datetime(2024, 3, 31, 2, 30, tzinfo=berlin)
print(skipped, skipped.replace(fold=1), skipped.astimezone(timezone.utc).astimezone(berlin))
