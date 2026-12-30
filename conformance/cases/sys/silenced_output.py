# behaviour: sys.stdout.can-be-silenced-after-a-broken-pipe
import os
import sys

print("before", flush=True)
reader, writer = os.pipe()
os.close(reader)
os.dup2(writer, sys.stdout.fileno())
try:
    print("lost", flush=True)
except BrokenPipeError as error:
    print(error, file=sys.stderr)
    os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
    sys.exit(3)
