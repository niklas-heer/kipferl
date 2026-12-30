# behaviour: os.pread.reads-without-moving
# behaviour: os.pwrite.writes-without-moving
import os

fd = os.open("data.bin", os.O_RDWR | os.O_CREAT)
print(os.write(fd, b"0123456789"), os.lseek(fd, 0, os.SEEK_CUR))
print(os.pread(fd, 4, 2), os.pread(fd, 4, 8), os.pread(fd, 4, 20))
print(os.pwrite(fd, b"AB", 1), os.lseek(fd, 0, os.SEEK_CUR))
os.close(fd)
with open("data.bin") as file:
    print(file.read())
try:
    os.pread(fd, 1, 0)
except OSError as error:
    print(type(error).__name__, error.args)
