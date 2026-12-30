# behaviour: time.sleep.waits-without-using-the-processor
import time

start, busy = time.monotonic(), time.process_time()
print(time.sleep(0.3), time.monotonic() - start >= 0.3, time.process_time() - busy < 0.2)
try:
    time.sleep(-1)
except ValueError as error:
    print(error)
