# behaviour: shutil.move.moves-into-directories
# file: a.txt "a"
# file: b.txt "b"
# file: dir/b.txt "old"
import os
import shutil

print(shutil.move("a.txt", "dir"), os.path.exists("a.txt"), shutil.move("dir/a.txt", "c.txt"))
try:
    shutil.move("b.txt", "dir")
except shutil.Error as error:
    print(error)
