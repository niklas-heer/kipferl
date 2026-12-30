# behaviour: os.replace.overwrites-the-target
# file: new.txt "new"
# file: old.txt "old"
import os

os.replace("new.txt", "old.txt")
print(sorted(os.listdir(".")), open("old.txt").read())
try:
    os.replace("missing", "other")
except FileNotFoundError as error:
    print(error, error.filename, error.filename2)
