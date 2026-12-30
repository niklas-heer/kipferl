# behaviour: zoneinfo.ZoneInfo.rejects-unknown-and-unsafe-keys
# known-failure[built]: kipferl build refuses to import zoneinfo, although kipferl run knows it
# known-signature[built]: kipferl build failed: Error: Build failed: case.py:2: unsupported import 'zoneinfo'. Add a local zoneinfo/__init__.py or zoneinfo.py, use 'kipferl add <distribution>' for a compatible PyPI package, or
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
