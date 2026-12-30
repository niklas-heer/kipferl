# behaviour: tarfile.TarFile.extractfile.returns-a-seekable-file
# behaviour: tarfile.TarFile.extract.writes-one-member
# profiles: full
import io
import os
import tarfile

stream = io.BytesIO()
with tarfile.open(fileobj=stream, mode="w", pax_headers={"comment": "nightly"}) as archive:
    info = tarfile.TarInfo("data/lines.txt")
    content = b"".join(b"line %d\n" % number for number in range(3000))
    info.size, info.mtime, info.mode = len(content), 1600000000, 0o750
    archive.addfile(info, io.BytesIO(content))
stream.seek(0)
with tarfile.open(fileobj=stream) as archive:
    file = archive.extractfile("data/lines.txt")
    print(file.readline(), file.tell(), file.seek(-10, os.SEEK_END), file.read(), file.seek(7), file.read(6), file.seek(0))
    print(sum(1 for _ in file), file.readable(), file.writable(), file.seekable(), file.name)
    print(io.TextIOWrapper(archive.extractfile("data/lines.txt")).readlines()[-1:], archive.pax_headers)
    archive.extract("data/lines.txt", "out", filter="data")
    status = os.stat("out/data/lines.txt")
    print(status.st_size, status.st_mtime, oct(status.st_mode))
    for call in (lambda: archive.getmember("none"), lambda: archive.add("x"), lambda: archive.extract("none", filter="data")):
        try:
            print(call())
        except Exception as error:
            print(type(error).__name__, error)
print(stream.closed)
try:
    archive.getnames()
except OSError as error:
    print(type(error).__name__, error)
