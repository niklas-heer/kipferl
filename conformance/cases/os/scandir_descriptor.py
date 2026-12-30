# behaviour: os.scandir.of-an-open-folder
# file: top/a.txt "abc"
# file: top/sub/b.txt ""
# The entries belong to the open folder, not to files of the current folder with the same name.
# file: a.txt "a longer text"
import os

os.symlink("a.txt", "top/link")
os.symlink("missing", "top/broken")
folder = os.open("top", os.O_RDONLY)
with os.scandir(folder) as entries:
    for entry in sorted(entries, key=lambda entry: entry.name):
        print(entry.name, entry.path, entry.is_dir(), entry.is_file(), entry.is_symlink(), repr(entry))
        try:
            print(entry.stat(follow_symlinks=False).st_ino == os.lstat("top/" + entry.name).st_ino)
            print(entry.stat().st_ino == os.stat("top/" + entry.name).st_ino)
        except FileNotFoundError as error:
            print(error)
os.close(folder)
