# behaviour: tarfile.open.reads-and-writes-gzip
# behaviour: tarfile.open.has-stream-modes
# behaviour: tarfile.open.rejects-unknown-modes
# behaviour: tarfile.is_tarfile.recognizes-archives
# profiles: full
import io
import os
import tarfile

with open("a.txt", "wb") as stream:
    stream.write(b"line\n" * 9000)
for mode, options in (("w:gz", {}), ("w:gz", {"compresslevel": 6}), ("w|gz", {}), ("w|", {}), ("x:", {})):
    name = "a" + str(len(options)) + mode.replace(":", "_").replace("|", "-") + ".tar"
    with tarfile.open(name, mode, **options) as archive:
        archive.add("a.txt")
    with open(name, "rb") as stream:
        print(mode, stream.read(2) == b"\x1f\x8b", tarfile.is_tarfile(name))
    with tarfile.open(name) as archive:
        print(archive.getnames(), len(archive.extractfile("a.txt").read()))
    with tarfile.open(name, "r|*") as archive:
        print([(info.name, len(archive.extractfile(info).read())) for info in archive])
for name, mode in (("a.txt", "r:gz"), ("a.txt", "r:"), ("a.txt", "r:zip"), ("a.txt", "q"), ("none.tar", "r"), ("a0w_gz.tar", "a:gz"), (None, "r")):
    try:
        print(tarfile.open(name, mode))
    except Exception as error:
        print(mode, type(error).__name__, error)
for name in ("a0w_gz.tar", "a1w_gz.tar", "a0w-gz.tar", "a0w-.tar", "a0x_.tar"):
    os.remove(name)
print(tarfile.is_tarfile("a.txt"), tarfile.is_tarfile(io.BytesIO(b"")), issubclass(tarfile.ReadError, tarfile.TarError))
