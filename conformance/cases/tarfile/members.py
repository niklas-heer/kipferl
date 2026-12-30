# behaviour: tarfile.TarFile.getnames.lists-every-member
# behaviour: tarfile.TarFile.extractfile.takes-the-last-member-and-follows-links
# profiles: full
import base64
import gzip
import tarfile

# dir/, dir/a.txt, b.txt twice, dir/link -> a.txt, hard -> dir/a.txt, empty
ARCHIVE = (
    "H4sIAAAAAAAC/+3XQQ7CIBRFUZbSFSgtUNaDtsZGrabFRHcvOqwOjAbahHsmMGPw8vjQdMNaRCaDWuvXGkzXD/vaVFIURiRwHb0b"
    "wpEiT03I3638zc+av5rkb7U1opDkH925bwXytYnc/e/6b6b3v60q+p/CrhtGTw3o/6z9r9/7r+h/CmO7PfcNPcjV8/1/7PrDov5/"
    "pVQmzP/KJbicMu//3g3R2/9L/irkX6b4nGaef3u6+PvS8pdWlpr5DwAAAAAAAAD/eACjvlxLACgAAA=="
)
data = gzip.decompress(base64.b64decode(ARCHIVE))
with open("a.tar", "wb") as stream:
    stream.write(data)
with tarfile.open("a.tar") as archive:
    print(archive.getnames())
    for name in ("dir/a.txt", "b.txt", "dir/link", "hard", "empty"):
        print(name, archive.extractfile(name).read())
    print(archive.extractfile("dir"))
    try:
        archive.extractfile("missing")
    except KeyError as error:
        print(error)
