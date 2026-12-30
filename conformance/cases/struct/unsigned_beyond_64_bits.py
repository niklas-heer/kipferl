# behaviour: struct.unpack.reads-large-unsigned-values
# known-failure: integers are limited to 64 bits
# known-signature: OverflowError: integer overflow: the result does not fit in a 64-bit int
# known-about: builtins.int, struct.unpack
import struct

print(struct.unpack("<Q", b"\xff" * 8))
