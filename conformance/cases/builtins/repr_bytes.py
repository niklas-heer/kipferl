# behaviour: builtins.bytes.repr-of-every-byte
print(bytes([0, 252, 0, 0, 0, 0, 246, 1]))
print(b"it's", b'a"b', b"'\"", b"\\", "é€😀".encode())
print(str(b"\xc3\xa9"), "%s %r" % (b"\xc3", b"\xa9"), [b"\xc3\xa9"])
for value in range(256):
    print(bytes([value]))

# All pairs, as one number for each first byte. The text has up to 11 bytes, and each half fits in 64 bits.
for first in range(256):
    total = 0
    for second in range(256):
        text = repr(bytes([first, second])).encode()
        total = (total * 31 + int.from_bytes(text[:6], "big")) % 1000003
        total = (total * 31 + int.from_bytes(text[6:], "big")) % 1000003
    print(first, total)
