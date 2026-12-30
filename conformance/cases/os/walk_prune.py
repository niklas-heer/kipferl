# behaviour: os.walk.skips-removed-directories
# file: top/keep/a.txt ""
# file: top/skip/b.txt ""
import os

for root, directories, files in os.walk("top"):
    if "skip" in directories:
        directories.remove("skip")
    print(root, directories, files)
