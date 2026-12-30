# behaviour: shutil.copy2.keeps-the-modification-time
# file: a.txt "content"
import os
import shutil

os.utime("a.txt", (1000, 2000))
print(shutil.copy2("a.txt", "b.txt"), os.stat("b.txt").st_mtime)
