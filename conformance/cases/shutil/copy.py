# behaviour: shutil.copy.copies-content-and-mode
# file: a.txt "content"
# file: dir/x ""
import os
import shutil

os.chmod("a.txt", 0o600)
print(shutil.copy("a.txt", "b.txt"), shutil.copy("a.txt", "dir"), open("dir/a.txt").read(), "%o" % os.stat("b.txt").st_mode)
try:
    shutil.copy("a.txt", "a.txt")
except shutil.SameFileError as error:
    print(error)
try:
    shutil.copy("missing", "c.txt")
except FileNotFoundError as error:
    print(error, os.path.exists("c.txt"))
