# behaviour: tarfile.TarFile.extractall.stops-members-that-leave-the-target
# behaviour: tarfile.data_filter.cleans-the-metadata
# profiles: full
import io
import os
import tarfile

LINK = tarfile.SYMTYPE


def pack(*members):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w") as archive:
        for name, kind, target, mode in members:
            info = tarfile.TarInfo(name)
            info.type, info.linkname, info.mode = kind, target, mode
            info.size = 1 if kind == tarfile.REGTYPE else 0
            archive.addfile(info, io.BytesIO(b"x"))
    stream.seek(0)
    return stream


attacks = {
    "parent": [("../a", tarfile.REGTYPE, "", 0o644)],
    "hidden parent": [("a/../../b", tarfile.REGTYPE, "", 0o644)],
    "absolute": [("/abs/a", tarfile.REGTYPE, "", 0o644)],
    "link out": [("l", LINK, "../..", 0o777), ("l/a", tarfile.REGTYPE, "", 0o644)],
    "absolute link": [("l", LINK, "/etc", 0o777)],
    "hard link out": [("l", tarfile.LNKTYPE, "../../a", 0o644)],
    "loop": [("a", LINK, "b", 0o777), ("b", LINK, "a", 0o777), ("a/x", tarfile.REGTYPE, "", 0o644)],
    "device": [("d", tarfile.CHRTYPE, "", 0o644)],
    "long link": [("/".join(["d" * 247] * 16), tarfile.DIRTYPE, "", 0o755), ("z", LINK, "/".join(["d" * 247] * 16) + "/" + "../" * 16, 0o777), ("z/../../esc", tarfile.REGTYPE, "", 0o644)],
    "modes": [("s", tarfile.REGTYPE, "", 0o4777), ("n", tarfile.REGTYPE, "", 0o011), ("k", LINK, "x/../s", 0o777)],
}
for number, (name, members) in enumerate(attacks.items()):
    target = f"out{number}/dest"
    os.makedirs(target)
    try:
        with tarfile.open(fileobj=pack(*members)) as archive:
            archive.extractall(target, filter=tarfile.data_filter if number % 2 else "data")
        print(name, sorted((entry, oct(os.lstat(f"{target}/{entry}").st_mode)) for entry in os.listdir(target) if len(entry) < 100))
    except Exception as error:
        print(name, type(error).__name__, str(error).replace(os.getcwd(), "").replace("d" * 247, "D"))
    print(sorted(entry for entry in os.listdir(f"out{number}")), os.path.exists("a"), os.path.exists("esc"))
try:
    tarfile.open(fileobj=pack()).extractall("x", filter="nothing")
except ValueError as error:
    print(type(error).__name__, error)
