# behaviour: tarfile.TarFile.add.takes-whole-directories
# behaviour: tarfile.TarFile.add.asks-the-filter
# behaviour: tarfile.TarFile.gettarinfo.reads-owner-and-times
# profiles: full
import os
import tarfile

os.makedirs("tree/sub")
for name, text in (("a.txt", "alpha"), ("sub/b.txt", "beta"), ("sub/skip.tmp", "no")):
    with open("tree/" + name, "w") as stream:
        stream.write(text)
    os.utime("tree/" + name, (1700000000, 1700000000))
os.symlink("a.txt", "tree/link")
os.link("tree/a.txt", "tree/twin")


def keep(info):
    info.mode = info.mode & 0o700
    return None if info.name.endswith(".tmp") else info


with tarfile.open("tree.tar", "w") as archive:
    archive.add("tree", arcname="copy", filter=keep)
    archive.add("tree/sub", recursive=False)
    own = archive.gettarinfo("tree/sub/b.txt")
    print(own.name, own.size, own.mtime, own.uid == os.getuid(), own.uname != "", own.isfile())
with tarfile.open("tree.tar", "a") as archive:
    archive.add("tree/a.txt", "last.txt")
with tarfile.open("tree.tar") as archive:
    for info in archive.getmembers():
        print(info.name, oct(info.mode & 0o700), info.size, info.type, info.linkname)
    archive.list(verbose=False)
    print(archive.extractfile("copy/link").read(), archive.extractfile("copy/twin").read(), archive.extractfile("copy/sub"))
os.remove("tree.tar")
