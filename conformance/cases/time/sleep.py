# behaviour: time.sleep.waits-without-using-the-processor
# known-failure[core]: the core runtime keeps the processor busy while it sleeps, and accepts a negative length
# known-signature[core]: stdout line 1: expected 'None True True', got 'None True False'
import time

start, busy = time.monotonic(), time.process_time()
print(time.sleep(0.3), time.monotonic() - start >= 0.3, time.process_time() - busy < 0.2)
try:
    time.sleep(-1)
except ValueError as error:
    print(error)
