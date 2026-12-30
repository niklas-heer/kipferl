# behaviour: os.walk.yields-directories-and-files
# file: top/a.txt ""
# file: top/sub/b.txt ""
# file: top/sub/deep/c.txt ""
import os

for root, directories, files in os.walk("top"):
    directories.sort()
    print(root, directories, sorted(files))
print([root for root, _, _ in os.walk("top/sub", topdown=False)])
print(list(os.walk("missing")))
