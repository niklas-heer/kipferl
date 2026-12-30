# behaviour: hmac.new.requires-a-digest-and-bytes
# behaviour: hmac.compare_digest.rejects-non-ascii-text
# profiles: full
import hashlib
import hmac

print(hmac.new(b"k", b"m", "sha256").hexdigest(), hmac.new(bytearray(b"k"), None, hashlib.sha1).hexdigest())
for action in (
    lambda: hmac.new(b"k", b"m"),
    lambda: hmac.new("k", b"m", "sha256"),
    lambda: hmac.new(b"k", "m", "sha256"),
    lambda: hmac.compare_digest("\u00fc", "\u00fc"),
):
    try:
        print(action())
    except TypeError as error:
        print(error)
