# behaviour: struct.calcsize.follows-native-and-standard-sizes
# behaviour: struct.pack.aligns-native-values
import struct

for text in ("l", "L", "bi", "ib", "bhq", "bx", "b0i", "0i", "bq", "hbl"):
    print(text, [struct.calcsize(prefix + text) for prefix in ("", "@", "=", "<", ">", "!")])
print(struct.pack("<l", 1), struct.pack(">L", 4294967295), struct.pack("bi", 1, 2), struct.pack("0i"))
print(struct.unpack("<l", b"\xff\xff\xff\xff"), struct.unpack(">L", b"\xff\xff\xff\xff"))
print(struct.unpack("bi", struct.pack("bi", -1, 7)), struct.unpack("bhq", struct.pack("bhq", 1, 2, 3)))
for text, value in (("<l", 2**31), ("<L", -1), ("<L", 2**32), ("b", 128), ("H", 65536)):
    try:
        print(struct.pack(text, value))
    except struct.error as error:
        print(text, value, error.args)
print(struct.unpack("<Q", b"\xff" * 7 + b"\x7f"))
