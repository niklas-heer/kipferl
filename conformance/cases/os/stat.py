# behaviour: os.stat.reports-size-mode-and-times
# file: in.txt "hello"
# known-failure[built]: kipferl build refuses to import stat, although kipferl run knows it
# known-signature[built]: kipferl build failed: Error: Build failed: case.py:4: unsupported import 'stat'. Add a local stat/__init__.py or stat.py, use 'kipferl add <distribution>' for a compatible PyPI package, or use a suppo
import os
import stat

os.chmod("in.txt", 0o640)
os.utime("in.txt", (1000, 2000))
status = os.stat("in.txt")
print(status.st_size, "%o" % status.st_mode, status.st_mtime, status.st_mtime_ns, status.st_atime, status[6])
print(stat.S_ISREG(status.st_mode), stat.S_ISDIR(status.st_mode), stat.filemode(status.st_mode))
try:
    os.stat("missing")
except FileNotFoundError as error:
    print(error)
