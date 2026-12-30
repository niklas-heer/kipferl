# behaviour: os.remove.reports-missing-files
# file: a.txt ""
# file: sub/b.txt ""
import os

os.remove("a.txt")
print(os.path.exists("a.txt"))
for path in ["a.txt", "sub"]:
    try:
        os.remove(path)
    except OSError as error:
        print(error.filename)
try:
    os.rmdir("sub")
except OSError as error:
    print(type(error).__name__, error.filename)
