# behaviour: tarfile.TarInfo.name.is-the-path-in-the-archive
# behaviour: tarfile.TarInfo.uid.is-stored
# behaviour: tarfile.TarInfo.gid.is-stored
# behaviour: tarfile.TarInfo.uname.is-stored
# behaviour: tarfile.TarInfo.gname.is-stored
# behaviour: tarfile.TarInfo.isfile.is-false-for-folders-and-links
# profiles: full
import io
import tarfile

archive = io.BytesIO()
with tarfile.open(fileobj=archive, mode="w") as tar:
    for name, kind in (("folder", tarfile.DIRTYPE), ("folder/a.txt", tarfile.REGTYPE), ("folder/link", tarfile.SYMTYPE), ("n" * 120, tarfile.REGTYPE)):
        member = tarfile.TarInfo(name)
        member.type = kind
        member.uid, member.gid, member.uname, member.gname = 1000, 3_000_000, "somebody", "caf\u00e9"
        member.size = 3 if member.isfile() else 0
        tar.addfile(member, io.BytesIO(b"abc"))
archive.seek(0)
with tarfile.open(fileobj=archive) as tar:
    for member in tar:
        print(member.name[:20], len(member.name), member.uid, member.gid, member.uname, member.gname, member.isfile(), member.size)
fresh = tarfile.TarInfo()
print(repr(fresh.name), fresh.uid, fresh.gid, repr(fresh.uname), repr(fresh.gname), fresh.isfile())
