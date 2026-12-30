# behaviour: runtime.signals.uncaught-sigint-ends-by-sigint
# volatile: traceback
import os
import signal

print("before", flush=True)
os.kill(os.getpid(), signal.SIGINT)
print("not reached")
