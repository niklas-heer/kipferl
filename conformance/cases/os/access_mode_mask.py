# behaviour: os.O_ACCMODE.masks-the-access-mode
import os
print(os.O_ACCMODE)
for flags in (os.O_RDONLY, os.O_WRONLY | os.O_CREAT, os.O_RDWR | os.O_CLOEXEC):
    print(flags & os.O_ACCMODE)
