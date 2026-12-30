# behaviour: struct.Struct.reads-and-writes-buffers
# behaviour: struct.iter_unpack.yields-every-record
import struct

record = struct.Struct("<h2s")
print(record.size, record.format, record.pack(1, b"ab"), record.unpack(b"\1\0ab"), record.unpack_from(b"--\1\0ab", 2))
print(list(record.iter_unpack(b"\1\0ab\2\0cd")), list(struct.iter_unpack(">H", b"\0\1\0\2")))
buffer = bytearray(8)
record.pack_into(buffer, 1, 5, b"zz")
struct.pack_into(">H", buffer, -2, 258)
print(buffer, struct.unpack_from(">H", buffer, -2))
for offset in (6, -3, -9):
    for action in (lambda: record.pack_into(buffer, offset, 5, b"zz"), lambda: record.unpack_from(buffer, offset)):
        try:
            action()
        except struct.error as error:
            print(offset, type(error).__name__, error)
try:
    struct.iter_unpack("<h", b"\1\2\3")
except struct.error as error:
    print(type(error).__name__, error)
