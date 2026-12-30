# behaviour: zipfile.ZipFile.opens-several-entries-at-once
# profiles: full
import io
import zipfile

stream = io.BytesIO()
with zipfile.ZipFile(stream, "w", zipfile.ZIP_DEFLATED) as archive:
    archive.writestr("lines", "one\ntwo\nthree\n")
    archive.writestr("numbers", "0123456789" * 1000)
with zipfile.ZipFile(stream) as archive, archive.open("lines") as lines, archive.open("numbers") as numbers:
    print(lines.readline(), numbers.read(3), lines.readline(), numbers.read(3), lines.tell(), numbers.tell())
    print(numbers.seek(9995), numbers.read(), numbers.seek(2), numbers.read(2), numbers.seek(-1, 2), numbers.read())
    print(lines.name, lines.readable(), list(lines), lines.read())
    print(list(io.TextIOWrapper(archive.open("lines"), encoding="utf-8")))
