# behaviour: zipfile.ZipFile.appends-to-an-archive
# behaviour: zipfile.is_zipfile.takes-names-and-file-objects
# profiles: full
import io
import zipfile

stream = io.BytesIO(b"other data")
with zipfile.ZipFile(stream, "a") as archive:
    archive.writestr("first", "1")
with zipfile.ZipFile(stream, "a") as archive:
    archive.writestr("second", "2" * 50, compress_type=zipfile.ZIP_DEFLATED)
with zipfile.ZipFile(stream) as archive:
    print(archive.namelist(), archive.read("first"), archive.read("second"))
print(stream.getvalue()[:10], zipfile.is_zipfile(stream), zipfile.is_zipfile(io.BytesIO(b"text")), zipfile.is_zipfile("missing"))
