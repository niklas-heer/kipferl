# behaviour: runtime.signals.sigterm-ends-the-program
import os
import signal
import sys

print("before")
sys.stdout.flush()
os.kill(os.getpid(), signal.SIGTERM)
print("not reached")
