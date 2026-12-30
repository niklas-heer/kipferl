# behaviour: shutil.copytree.copies-the-whole-tree
# behaviour: shutil.ignore_patterns.skips-matching-names
# file: src/a.py "a"
# file: src/b.pyc "b"
# file: src/sub/c.py "c"
import os
import shutil

print(shutil.copytree("src", "dst", ignore=shutil.ignore_patterns("*.pyc")))
print([(root, sorted(files)) for root, _, files in os.walk("dst")])
try:
    shutil.copytree("src", "dst")
except FileExistsError as error:
    print(error)
print(shutil.copytree("src", "dst", dirs_exist_ok=True), sorted(os.listdir("dst")))
