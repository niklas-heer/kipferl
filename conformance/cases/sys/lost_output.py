# behaviour: sys.exit.reports-output-that-could-not-be-written
import os
import sys

print("before", flush=True)
reader, writer = os.pipe()
os.close(reader)
os.dup2(writer, sys.stdout.fileno())
print("lost")
