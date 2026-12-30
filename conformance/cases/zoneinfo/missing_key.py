# behaviour: zoneinfo.ZoneInfo.rejects-unknown-and-unsafe-keys
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError, available_timezones

try:
    ZoneInfo("Mars/Olympus")
except ZoneInfoNotFoundError as error:
    print(error, isinstance(error, KeyError))
for key in ("/etc/localtime", "../secret", "Europe/../UTC"):
    try:
        ZoneInfo(key)
    except ValueError as error:
        print(type(error).__name__, error)
zones = available_timezones()
print(type(zones).__name__, "Europe/Berlin" in zones, "UTC" in zones, "posix/UTC" in zones, len(zones) > 300)
