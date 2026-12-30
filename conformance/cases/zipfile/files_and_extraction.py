# behaviour: zipfile.ZipFile.adds-files-and-extracts-them
# profiles: full
import os
import shutil
import zipfile
from pathlib import Path

os.makedirs("source/sub")
Path("source/one.txt").write_text("one\n" * 100)
Path("source/sub/two.txt").write_text("two")
with zipfile.ZipFile("files.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
    for path in sorted(Path("source").rglob("*")):
        archive.write(path, path.relative_to("source"))
    archive.write("source/one.txt", compress_type=zipfile.ZIP_STORED)
with zipfile.ZipFile("files.zip") as archive:
    print([(info.filename, info.compress_type, info.file_size) for info in archive.infolist()])
    print(archive.extract("sub/two.txt", "single"))
    archive.extractall("all")
print(sorted(str(path) for path in Path("all").rglob("*")), Path("all/one.txt").read_text() == "one\n" * 100)
with zipfile.ZipFile("evil.zip", "w") as archive:
    archive.writestr("../../up.txt", "up")
    archive.writestr("/absolute.txt", "absolute")
with zipfile.ZipFile("evil.zip") as archive:
    archive.extractall("safe")
print(sorted(os.listdir("safe")), os.path.exists("../up.txt"))
os.remove("files.zip")
os.remove("evil.zip")
for folder in ("source", "single", "all", "safe"):
    shutil.rmtree(folder)
