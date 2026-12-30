# behaviour: gzip.open.returns-the-data-before-a-damaged-end
# profiles: full
import gzip
import io

data = gzip.compress(b"content" * 50, mtime=0)
for damaged in (data[:-3], data[:-8] + b"12345678", data[:-4] + b"\0\0\0\0", data + b"junk", data + b"\0\0"):
    for size in (350, 351, -1):
        try:
            with gzip.open(io.BytesIO(damaged)) as stream:
                print(size, len(stream.read(size)), len(stream.read(1)))
        except (OSError, EOFError) as error:
            print(size, type(error).__name__, error)
