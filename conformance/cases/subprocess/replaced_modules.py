# behaviour: subprocess.run.stops-a-late-process-when-imports-are-blocked
# behaviour: subprocess.CalledProcessError.uses-the-signal-name-of-its-module
# behaviour: sys.modules.blocking-a-name-keeps-subprocess-working
import subprocess
import sys
import types

fake = types.SimpleNamespace(Signals=lambda number: "patched", SIGTERM=15, SIGKILL=9)
real, subprocess.signal = subprocess.signal, fake
print(subprocess.CalledProcessError(-15, "x"))
subprocess.signal = real

# A process that takes too long is stopped, also if nothing can be imported any more.
sys.modules["signal"] = None
try:
    subprocess.run(["/bin/sh", "-c", "sleep 0.5; echo survived"], timeout=0.05)
except Exception as error:
    print(type(error).__name__)

sys.modules["io"] = None
print(subprocess.check_output(["/bin/echo", "read"]))
