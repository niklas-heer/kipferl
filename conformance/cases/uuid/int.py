# behaviour: uuid.UUID.int.holds-128-bits
# known-failure: the number of a UUID has 128 bits and an int at most 64, so reading it raises OverflowError
# known-signature: OverflowError: integer overflow: the result does not fit in a 64-bit int
# known-about: uuid.UUID.int
import uuid

print(uuid.UUID("12345678-1234-4678-9234-567812345678").int)
