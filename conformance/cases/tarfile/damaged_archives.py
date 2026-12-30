# behaviour: tarfile.open.reports-damaged-archives
# behaviour: tarfile.TarInfo.frombuf.checks-the-header
# profiles: full
import io
import tarfile

stream = io.BytesIO()
with tarfile.open(fileobj=stream, mode="w") as archive:
    for name in ("a", "b"):
        info = tarfile.TarInfo(name)
        info.size = 700
        archive.addfile(info, io.BytesIO(b"x" * 700))
data = stream.getvalue()
for length in (0, 100, 600, 1200, 1700, 4000):
    try:
        with tarfile.open(fileobj=io.BytesIO(data[:length]), mode="r:") as archive:
            print(length, archive.getnames(), len(archive.extractfile("a").read()))
    except (tarfile.TarError, KeyError) as error:
        print(length, type(error).__name__, error)
for block in (b"", b"abc", bytes(512), b"a" * 512, b"b" + data[1:512]):
    try:
        print(tarfile.TarInfo.frombuf(block, "utf-8", "strict").name)
    except tarfile.HeaderError as error:
        print(type(error).__name__, error)
