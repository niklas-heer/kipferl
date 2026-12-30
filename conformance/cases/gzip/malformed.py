# behaviour: gzip.decompress.names-the-damage
# profiles: full
import gzip

data = gzip.compress(b"ab")
for damaged in (data + b"junk", data[:-3], data[:12], b"ab"):
    try:
        print(gzip.decompress(damaged))
    except (OSError, EOFError, ValueError) as error:
        print(type(error).__name__, error.args)
