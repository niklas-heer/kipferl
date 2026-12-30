# behaviour: hashlib.sha256.accepts-only-bytes
# profiles: full
import hashlib

print(hashlib.sha256(b"abc").hexdigest(), hashlib.sha256(bytearray(b"abc")).hexdigest() == hashlib.sha256(b"abc").hexdigest())
for value in ("abc", None, 5, [1]):
    for create in (hashlib.md5, hashlib.sha256, lambda data: hashlib.new("sha1", data), lambda data: hashlib.sha512().update(data)):
        try:
            create(value)
            print("accepted")
        except TypeError as error:
            print(error)
