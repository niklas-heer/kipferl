# behaviour: builtins.bytes.repr-of-every-byte
print(bytes([0, 252, 0, 0, 0, 0, 246, 1]))
print(b"it's", b'a"b', b"'\"", b"\\", "é€😀".encode())
print(str(b"\xc3\xa9"), "%s %r" % (b"\xc3", b"\xa9"), [b"\xc3\xa9"])
for value in range(256):
    print(bytes([value]))


def checksum(text, total):
    for letter in text:
        total = (total * 31 + ord(letter)) % 1000003
    return total


# All pairs, as one number for each first byte.
for first in range(256):
    total = 0
    for second in range(256):
        total = checksum(repr(bytes([first, second])), total)
    print(first, total)
