# behaviour: os.symlink.creates-a-link
# behaviour: os.readlink.returns-the-target
# file: data.txt "content"
import os

os.symlink("data.txt", "link")
os.symlink("nowhere", "broken")
print(os.readlink("link"), os.path.islink("link"), os.path.exists("broken"), os.path.lexists("broken"))
print(open("link").read(), os.lstat("link").st_size)
try:
    os.readlink("data.txt")
except OSError as error:
    print(type(error).__name__, error.errno, error.filename)
