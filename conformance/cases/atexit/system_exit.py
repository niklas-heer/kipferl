# behaviour: atexit.register.runs-after-system-exit
import atexit
import sys

atexit.register(lambda: print("first"))
atexit.register(lambda: print("second"))
print("exiting")
sys.exit(5)
