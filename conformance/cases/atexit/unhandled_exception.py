# behaviour: atexit.register.runs-after-unhandled-exception
# volatile: traceback
import atexit

atexit.register(lambda: print("first"))
atexit.register(lambda: print("second"))
raise RuntimeError("boom")
