# behaviour: struct.pack.supports-text-characters-booleans-and-half-floats
# behaviour: struct.unpack.supports-text-characters-booleans-and-half-floats
import struct

for format, values in (
    ("<4sH", (b"PK", 7)), ("3s", (b"abcdef",)), ("0s", (b"a",)), ("5p", (b"abcdefg",)), ("5p", (b"a",)),
    ("2c?", (b"a", b"\n", 5)), (">e", (1.5,)), ("<3e", (0.1, -65504.0, 2.5)), ("> h 2x b", (1, -2)), ("bi", (1, 2)),
):
    data = struct.pack(format, *values)
    print(format, struct.calcsize(format), data, struct.unpack(format, data))
