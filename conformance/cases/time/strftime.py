# behaviour: time.strftime.formats-a-time-tuple
# behaviour: time.asctime.formats-like-c
# known-failure[core]: the core runtime has only a small part of the time module
# known-signature[core]: AttributeError: 'module' object has no attribute 'gmtime'
import time

moment = time.gmtime(1700000000)
print(time.strftime("%Y-%m-%d %H:%M:%S %j %a %B %p %I", moment), "|", time.asctime(moment), "|", time.ctime(0))
try:
    time.strftime("%Y", (2024, 13, 1, 0, 0, 0, 0, 0, 0))
except ValueError as error:
    print(error)
