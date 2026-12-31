# behaviour: struct.unpack.reads-large-unsigned-values
# known-failure: an int has at most 64 bits, so a larger number raises OverflowError
# known-signature: OverflowError: integer overflow: the result does not fit in a 64-bit int
# known-about: struct.unpack
# known-when: the data holds an unsigned 64-bit number of 2**63 or more
import struct

print(struct.unpack("<Q", b"\xff" * 8))
