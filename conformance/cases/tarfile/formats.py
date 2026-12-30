# behaviour: tarfile.TarFile.addfile.writes-the-same-bytes-as-cpython
# behaviour: tarfile.TarInfo.tobuf.reports-what-a-format-cannot-hold
# profiles: full
import hashlib
import io
import tarfile


def member(**values):
    info = tarfile.TarInfo(values.pop("name", "notes.txt"))
    for name, value in values.items():
        setattr(info, name, value)
    return info


for form in (tarfile.USTAR_FORMAT, tarfile.GNU_FORMAT, tarfile.PAX_FORMAT):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=form) as archive:
        archive.addfile(member(size=5, mtime=1700000000, uname="me", gname="us", uid=1000, gid=100), io.BytesIO(b"hello"))
        archive.addfile(member(name="folder", type=tarfile.DIRTYPE, mode=0o755))
        archive.addfile(member(name="a/" * 55 + "deep.txt", mtime=5))
        archive.addfile(member(name="link", type=tarfile.SYMTYPE, linkname="notes.txt"))
    data = stream.getvalue()
    print(form, len(data), hashlib.sha256(data).hexdigest())
    stream.seek(0)
    with tarfile.open(fileobj=stream) as archive:
        for info in archive:
            print(info.name[-12:], oct(info.mode), info.size, info.mtime, info.type, info.linkname, info.uid, info.gid, info.uname, info.offset_data)
odd = {
    "long name": {"name": "x" * 130}, "umlaut": {"name": "\u00e4"}, "long target": {"type": tarfile.SYMTYPE, "linkname": "y" * 130}, "8 GiB": {"size": 8**11},
    "float time": {"mtime": 1.75}, "negative time": {"mtime": -3}, "big uid": {"uid": 8**7}, "no mode": {"mode": None},
}
for name, values in odd.items():
    for form in (tarfile.USTAR_FORMAT, tarfile.GNU_FORMAT, tarfile.PAX_FORMAT):
        try:
            data = member(**values).tobuf(form)
            again = tarfile.TarInfo.frombuf(data[-512:], "utf-8", "surrogateescape")
            print(name, form, len(data), hashlib.sha256(data).hexdigest()[:16], again.name[:5], again.mtime, again.uid, again.size)
        except ValueError as error:
            print(name, form, type(error).__name__, error)
