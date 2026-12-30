# behaviour: signal.pause.returns-after-a-handler
import signal

signal.signal(signal.SIGALRM, lambda number, frame: print("called with", number == signal.SIGALRM))
signal.setitimer(signal.ITIMER_REAL, 0.05)
print(signal.pause())
