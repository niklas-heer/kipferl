# behaviour: tarfile.open.writes-an-archive
# profiles: full
# known-failure: tarfile can only read uncompressed archives, write a ZIP file with zipfile or run tar
# known-signature: ValueError: only read mode is supported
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
