# behaviour: zipfile.ZipFile.writes-stored-and-deflated-entries
# behaviour: zipfile.ZipFile.lists-the-entries
# profiles: full
import os
import zipfile


def entry(name, kind=zipfile.ZIP_STORED):
    info = zipfile.ZipInfo(name, (2024, 2, 29, 13, 14, 15))
    info.compress_type = kind
    return info


data = bytes(range(256)) * 300
with zipfile.ZipFile("a.zip", "w") as archive:
    archive.writestr(entry("a.txt"), "héllo")
    archive.writestr(entry("b/ü.bin", zipfile.ZIP_DEFLATED), data)
    archive.mkdir("empty")
    with archive.open(entry("parts.txt"), "w") as stream:
        stream.write(b"12")
        stream.write(bytearray(b"34"))
    archive.comment = b"a comment"
with zipfile.ZipFile("a.zip") as archive:
    print(archive.namelist(), archive.comment, archive.testzip())
    for info in archive.infolist():
        print(info.filename, info.date_time, info.file_size, info.CRC, info.external_attr >> 16, info.is_dir())
    print(archive.read("a.txt"), archive.read("b/ü.bin") == data, archive.read("parts.txt"))
    print(archive.getinfo("a.txt"))
    print(archive.getinfo("b/ü.bin").compress_size < len(data))

os.remove("a.zip")
