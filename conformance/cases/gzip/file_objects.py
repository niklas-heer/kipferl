# behaviour: gzip.GzipFile.works-on-a-file-object
# behaviour: gzip.compress.accepts-compresslevel-and-mtime
# profiles: full
import gzip
import io

stream = io.BytesIO()
with gzip.GzipFile(filename="name.txt.gz", mode="wb", fileobj=stream, mtime=1) as archive:
    archive.write(b"content")
print(stream.closed, stream.getvalue()[:19], gzip.decompress(stream.getvalue()))
with gzip.GzipFile(fileobj=io.BytesIO(stream.getvalue())) as archive:
    print(archive.read(3), archive.mtime, archive.readable(), archive.writable())
print(gzip.compress(b"a", 9, mtime=5)[:10], gzip.compress(b"a", compresslevel=1, mtime=0)[:10])
