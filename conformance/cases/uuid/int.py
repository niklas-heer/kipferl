# behaviour: uuid.UUID.int.holds-128-bits
# known-failure: integers are limited to 64 bits
# known-signature: OverflowError: integer overflow: the result does not fit in a 64-bit int
# known-about: builtins.int, uuid.UUID.int
import uuid

print(uuid.UUID("12345678-1234-4678-9234-567812345678").int)
