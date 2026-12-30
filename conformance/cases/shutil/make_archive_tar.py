# behaviour: shutil.make_archive.writes-a-tar-file
# profiles: full
# known-failure: tar files cannot be written, use the format zip
# known-signature: ValueError: only read mode is supported
import os
import shutil
import tarfile

os.mkdir("tree")
with open("tree/a.txt", "w") as stream:
    stream.write("a")
for kind in ("tar", "gztar"):
    name = shutil.make_archive("result", kind, "tree")
    with tarfile.open(name) as archive:
        print(os.path.basename(name), sorted(archive.getnames()))
    os.remove(name)
shutil.rmtree("tree")
