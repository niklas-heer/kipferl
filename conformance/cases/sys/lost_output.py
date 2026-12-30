# behaviour: sys.stdout.reports-lost-output-at-exit
import os
import sys

print("before", flush=True)
reader, writer = os.pipe()
os.close(reader)
os.dup2(writer, sys.stdout.fileno())
print("lost")
