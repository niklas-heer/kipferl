# behaviour: binascii.crc32.continues-from-a-start-value
import binascii

print(binascii.crc32(b"abc"), binascii.crc32(b"c", binascii.crc32(b"ab")))
print(binascii.crc32(b"c", 5), binascii.crc32(b"", 7), binascii.crc32(b"a", -1), binascii.crc32(b"a", 2**33 + 5))
try:
    binascii.crc32(b"a", "x")
except TypeError as error:
    print(type(error).__name__, error.args)
