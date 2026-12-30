# behaviour: gzip.open.reads-and-writes-bytes-and-text
# behaviour: gzip.open.accepts-compresslevel
# profiles: full
import gzip
import os
import shutil

data = b"line\nother line\n" * 5000
for level in (0, 1, 6, 9):
    with gzip.open("a.gz", "wb", compresslevel=level) as stream:
        print(level, stream.write(data), stream.tell())
    with gzip.open("a.gz") as stream:
        print(stream.read() == data, stream.read(), os.path.getsize("a.gz") < len(data))
with gzip.open("t.gz", "wt", encoding="utf-8", newline="\n") as stream:
    stream.write("héllo\nwörld\n")
with gzip.open("t.gz", "at", encoding="utf-8") as stream:
    stream.write("more\n")
with gzip.open("t.gz", "rt", encoding="utf-8") as stream:
    print(list(stream))
with gzip.open("t.gz", "rb") as stream:
    print(stream.readline(), stream.tell(), stream.seek(1), stream.read(4), stream.seek(0), stream.readlines())
with open("plain", "wb") as target, gzip.open("a.gz", "rb") as source:
    shutil.copyfileobj(source, target)
print(os.path.getsize("plain"))
for name in ("a.gz", "t.gz", "plain"):
    os.remove(name)
