# behaviour: gzip.decompress.reads-every-member
# profiles: full
import gzip

first, second = gzip.compress(b"ab"), gzip.compress(b"cd" * 1000)
print(gzip.decompress(first + second) == b"ab" + b"cd" * 1000)
print(gzip.decompress(first + b"\0" * 7), gzip.decompress(first + b"\0\0" + first), gzip.decompress(b""))
