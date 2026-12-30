# behaviour: signal.alarm.interrupts-a-sleep
import signal
import time


class Late(Exception):
    pass


def handler(number, frame):
    raise Late("too slow")


signal.signal(signal.SIGALRM, handler)
signal.setitimer(signal.ITIMER_REAL, 0.1)
try:
    time.sleep(2)
    print("slept")
except Late as error:
    print("caught", error)
print(signal.alarm(100), signal.alarm(0) > 0)
