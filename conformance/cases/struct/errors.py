# behaviour: struct.pack.reports-wrong-values-and-formats
# behaviour: struct.unpack.reports-a-wrong-size
import struct

for format, values in (
    ("h", ()), ("h", (1, 2)), ("4", ()), ("z", ()), ("<n", (1,)), ("b", (128,)), ("<H", (-1,)), ("<l", (2**31,)),
    ("i", ("a",)), ("i", (1.5,)), ("d", ("a",)), ("s", ("a",)), ("c", (b"ab",)), ("<f", (1e39,)), ("<e", (65520.0,)),
):
    try:
        print(struct.pack(format, *values))
    except (struct.error, OverflowError) as error:
        print(format, values, type(error).__name__, error)
for format, data in (("2h", b"abc"), ("<q", b"")):
    try:
        print(struct.unpack(format, data))
    except struct.error as error:
        print(format, type(error).__name__, error)
print(issubclass(struct.error, ValueError))
