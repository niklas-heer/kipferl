# behaviour: time.gmtime.returns-named-fields
# behaviour: time.localtime.uses-the-time-zone
# env: TZ=Europe/Berlin
# known-failure[core]: the core runtime has only a small part of the time module
# known-signature[core]: AttributeError: 'module' object has no attribute 'gmtime'
import time

epoch = time.gmtime(0)
print(epoch, epoch.tm_year, epoch[3:6], len(epoch))
local = time.localtime(1720000000)
print(local.tm_hour, local.tm_isdst, local.tm_zone, local.tm_gmtoff, time.mktime(local))
print(time.timezone, time.altzone, time.daylight, time.tzname)
print(sorted([time.gmtime(9), epoch])[0] == epoch)
