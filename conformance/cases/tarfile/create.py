# behaviour: tarfile.open.writes-an-archive
# profiles: full
import os
import tarfile

with open("a.txt", "w") as stream:
    stream.write("content")
with tarfile.open("a.tar.gz", "w:gz") as archive:
    archive.add("a.txt", arcname="b.txt")
with tarfile.open("a.tar.gz") as archive:
    print(archive.getnames(), archive.extractfile("b.txt").read())
os.remove("a.txt")
os.remove("a.tar.gz")
