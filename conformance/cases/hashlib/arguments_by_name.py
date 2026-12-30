# behaviour: hashlib.md5.takes-its-argument-by-name
# behaviour: hashlib.sha1.takes-its-argument-by-name
# behaviour: hashlib.sha256.takes-its-argument-by-name
# behaviour: hashlib.sha512.takes-its-argument-by-name
# profiles: full
import hashlib

print(hashlib.md5(string=b"abc").hexdigest(), hashlib.md5(b"abc", usedforsecurity=False).hexdigest(), hashlib.md5(usedforsecurity=True).hexdigest())
print(hashlib.sha1(string=b"abc").hexdigest(), hashlib.sha1(b"abc", usedforsecurity=False).hexdigest())
print(hashlib.sha256(string=b"abc").hexdigest(), hashlib.sha256(b"abc", usedforsecurity=False).hexdigest())
print(hashlib.sha512(string=b"abc").hexdigest(), hashlib.sha512(b"abc", usedforsecurity=False).hexdigest())
for function in (hashlib.md5, hashlib.sha1, hashlib.sha256, hashlib.sha512):
    try:
        print(function(string="abc"))
    except TypeError as error:
        print(error)
