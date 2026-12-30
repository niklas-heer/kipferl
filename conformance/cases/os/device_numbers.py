# behaviour: os.makedev.joins-the-major-and-minor-number
# behaviour: os.major.reads-a-device-number
# behaviour: os.minor.reads-a-device-number
# behaviour: os.mknod.creates-a-named-pipe-or-a-file
# targets: linux
import os
import stat
import tempfile

for pair in ((8, 1), (0, 0), (300, 70000)):
    device = os.makedev(*pair)
    print(device, os.major(device), os.minor(device))
with tempfile.TemporaryDirectory() as folder:
    os.chdir(folder)
    os.mknod("pipe", stat.S_IFIFO | 0o600)
    os.mknod("file")
    os.mknod("open", mode=0o644)
    for name in ("pipe", "file", "open"):
        print(name, stat.filemode(os.stat(name).st_mode))
    for call in (lambda: os.mknod("file"), lambda: os.mknod("no/file"), lambda: os.makedev(-1, 2**40)):
        try:
            print(call())
        except (OSError, OverflowError) as error:
            print(type(error).__name__, error)
    os.chdir("/")
