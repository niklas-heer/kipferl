# behaviour: hashlib.HASH.update.adds-to-what-came-before
# behaviour: hashlib.HASH.hexdigest.writes-the-digest-as-text
# profiles: full
import hashlib

for name in ("md5", "sha1", "sha256", "sha512"):
    parts = hashlib.new(name)
    print(name, parts.hexdigest())
    print(parts.update(b"hello "), parts.update(bytearray(b"world")), parts.update(b""))
    print(parts.hexdigest(), parts.hexdigest() == hashlib.new(name, b"hello world").hexdigest(), parts.hexdigest() == parts.digest().hex())
other = hashlib.sha256(b"a")
copied = other.copy()
other.update(b"b")
print(copied.hexdigest()[:8], other.hexdigest()[:8], len(other.hexdigest()))
for value in ("text", 5, None):
    try:
        other.update(value)
    except TypeError as error:
        print(error)
