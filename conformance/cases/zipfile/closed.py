# behaviour: zipfile.ZipFile.read.fails-after-close
# profiles: full
import base64
import gzip
import zipfile

ARCHIVE = (
    "H4sIAAAAAAAC/wvwZmYRYWBg4GDgVZ8X27ZMwIwdyGOF4kS9koqS0x5nT55kZwhAUQlkMDAxQACITtFnRlPRLHanhxnIY4SalQQy"
    "azUDUBUjkwgzbjthoAGkEeICdC3olkOAAMNfRy2wU9DVozsFYYUPzGEB3qxsICFmIJwGpIvACgDRkyfPHgEAAA=="
)
with open("a.zip", "wb") as stream:
    stream.write(gzip.decompress(base64.b64decode(ARCHIVE)))
with zipfile.ZipFile("a.zip") as archive:
    print(archive.namelist(), archive.read("a.txt"), archive.read("d/"))
try:
    print(archive.read("a.txt"))
except ValueError as error:
    print(error)
