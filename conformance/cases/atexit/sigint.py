# behaviour: atexit.register.runs-after-sigint
# volatile: traceback
import atexit
import os
import signal

atexit.register(lambda: print("first"))
atexit.register(lambda: print("second"))
print("before", flush=True)
os.kill(os.getpid(), signal.SIGINT)
