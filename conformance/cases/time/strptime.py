# behaviour: time.strptime.parses-text
# known-failure[core]: the core runtime has only a small part of the time module
# known-signature[core]: AttributeError: 'module' object has no attribute 'strptime'
import time

print(time.strptime("2024-02-29 13:14:15", "%Y-%m-%d %H:%M:%S"))
try:
    time.strptime("today", "%Y")
except ValueError as error:
    print(error)
try:
    time.strptime("2024 rest", "%Y")
except ValueError as error:
    print(error)
