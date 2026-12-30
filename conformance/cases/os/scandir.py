# behaviour: os.scandir.yields-entries-with-types
# file: top/a.txt "abc"
# file: top/sub/b.txt ""
import os

with os.scandir("top") as entries:
    for entry in sorted(entries, key=lambda entry: entry.name):
        print(entry.name, entry.path, entry.is_dir(), entry.is_file(), entry.is_symlink(), repr(entry))
print([entry.stat().st_size for entry in os.scandir("top") if entry.is_file()])
try:
    os.scandir("missing")
except FileNotFoundError as error:
    print(error.errno, error.strerror, error.filename)
