# behaviour: gzip.decompress.names-the-damage
# profiles: full
# known-failure: damaged data raises a ValueError with another text
# known-signature: stdout line 1: expected 'BadGzipFile ("Not a gzipped file (b\'ju\')",)', got "ValueError ('invalid compressed data',)"
import gzip

data = gzip.compress(b"ab")
for damaged in (data + b"junk", data[:-3], data[:12], b"ab"):
    try:
        print(gzip.decompress(damaged))
    except (OSError, EOFError, ValueError) as error:
        print(type(error).__name__, error.args)
