# behaviour: shutil.rmtree.removes-a-tree
# file: top/sub/a.txt ""
import os
import shutil

shutil.rmtree("top")
print(os.path.exists("top"), shutil.rmtree("top", ignore_errors=True))
try:
    shutil.rmtree("top")
except FileNotFoundError as error:
    print(error)
