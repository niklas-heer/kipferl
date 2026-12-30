# behaviour: zipfile.ZipFile.reports-wrong-use-and-damage
# profiles: full
import io
import zipfile

stream = io.BytesIO()
with zipfile.ZipFile(stream, "w") as archive:
    archive.writestr("a", "AAAA")
content = stream.getvalue()


def read(data):
    return zipfile.ZipFile(io.BytesIO(data)).read("a")


for action in (
    lambda: read(content[:31] + b"B" + content[32:]),
    lambda: read(b"XX" + content[2:]),
    lambda: read(content[:30] + b"b" + content[31:]),
    lambda: read(content[:-1]),
    lambda: read(b"text"),
    lambda: zipfile.ZipFile(stream).read("missing"),
    lambda: zipfile.ZipFile(stream).writestr("b", "x"),
    lambda: archive.read("a"),
    lambda: zipfile.ZipFile(stream, "rb"),
    lambda: zipfile.ZipFile(io.BytesIO(), "w", 99),
    lambda: zipfile.ZipInfo("a", (1979, 1, 1, 0, 0, 0)),
):
    try:
        print(action())
    except (zipfile.BadZipFile, KeyError, ValueError, NotImplementedError) as error:
        print(type(error).__name__, error)
