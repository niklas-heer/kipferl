# behaviour: os.listdir.names-everything-but-the-folder-itself
# behaviour: os.DirEntry.name.is-the-name-alone
# behaviour: os.DirEntry.path.starts-with-the-given-folder
# behaviour: os.DirEntry.is_symlink.sees-a-link
# behaviour: os.path.isfile.follows-links
# behaviour: os.path.islink.sees-a-broken-link
# behaviour: os.path.getsize.counts-bytes
# file: top/a.txt "caf\u00e9"
# file: top/.hidden ""
# file: top/sub/b.txt "b"
import os

os.symlink("a.txt", "top/link")
os.symlink("nowhere", "top/broken")
print(sorted(os.listdir("top")), sorted(os.listdir()), sorted(os.listdir("top") + os.listdir("top/sub")))
print(sorted(os.listdir(b"top"))[1:3])
with os.scandir("top") as entries:
    found = sorted((entry.name, entry.path, entry.is_symlink()) for entry in entries)
print(found)
for name in ("a.txt", "sub", "link", "broken", "missing", ""):
    path = os.path.join("top", name)
    print(repr(path), os.path.isfile(path), os.path.islink(path))
print(os.path.getsize("top/a.txt"), os.path.getsize("top/.hidden"), os.path.getsize("top/link"))
for action in (os.listdir, os.path.getsize):
    try:
        action("missing")
    except OSError as error:
        print(type(error).__name__, error)
try:
    os.listdir("top/a.txt")
except OSError as error:
    print(type(error).__name__, error)
