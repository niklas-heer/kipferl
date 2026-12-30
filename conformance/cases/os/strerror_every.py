# behaviour: os.strerror.every-error-of-linux
import os

for number in range(134):
    print(number, os.strerror(number))
print(os.strerror(-1), os.strerror(9999))
try:
    open("/proc/self/mem/missing")
except OSError as error:
    print(error.errno, error.strerror)
