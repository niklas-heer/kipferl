# behaviour: shutil.make_archive.writes-a-zip-file
# behaviour: shutil.unpack_archive.reads-a-zip-file
# profiles: full
import os
import shutil
import zipfile

os.makedirs("tree/sub")
for name in ("tree/a.txt", "tree/sub/b.txt"):
    with open(name, "w") as stream:
        stream.write(name)
name = shutil.make_archive("result", "zip", "tree")
print(os.path.isabs(name), os.path.basename(name))
with zipfile.ZipFile(name) as archive:
    print(sorted(archive.namelist()), archive.read("sub/b.txt"))
print(os.path.basename(shutil.make_archive("other", "zip", root_dir=".", base_dir="tree/sub")))
print(zipfile.ZipFile("other.zip").namelist())
shutil.unpack_archive("result.zip", "copy")
print(sorted(os.listdir("copy")), open("copy/sub/b.txt").read())
os.remove("result.zip")
os.remove("other.zip")
shutil.rmtree("tree")
shutil.rmtree("copy")
