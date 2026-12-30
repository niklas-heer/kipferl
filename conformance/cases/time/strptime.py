# behaviour: time.strptime.parses-text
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
