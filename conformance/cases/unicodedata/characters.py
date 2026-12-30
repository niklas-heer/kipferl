# behaviour: unicodedata.combining.returns-the-class-of-a-mark
# behaviour: unicodedata.category.returns-two-letters
# behaviour: unicodedata.east_asian_width.returns-the-width
# behaviour: unicodedata.decomposition.returns-codes-with-their-tag
# profiles: full
import unicodedata
from binascii import crc32

for character in "aA1 \n\u0301\u0323\u00e9\u00bd\u6f22\uff21\uac00\u200b\ue000\u0378\ud800\U0001f600\U000e0100\U0010ffff":
    print(
        ascii(character),
        unicodedata.category(character),
        unicodedata.combining(character),
        unicodedata.east_asian_width(character),
        repr(unicodedata.decomposition(character)),
    )
for start, step in ((0, 3), (0x300, 1), (0x2000, 7), (0xA000, 41), (0xF900, 11), (0x10000, 59), (0x1D165, 5), (0xE0000, 31)):
    characters = [chr(code) for code in range(start, start + 0x60 * step, step)]
    print(
        hex(start),
        crc32(repr([unicodedata.category(character) for character in characters]).encode()),
        crc32(repr([unicodedata.combining(character) for character in characters]).encode()),
        crc32(repr([unicodedata.east_asian_width(character) for character in characters]).encode()),
        crc32(repr([unicodedata.decomposition(character) for character in characters]).encode()),
    )
for function in (unicodedata.category, unicodedata.combining, unicodedata.east_asian_width, unicodedata.decomposition):
    for value in ("ab", "", 1, None):
        try:
            print(function(value))
        except TypeError as error:
            print(error)
print(unicodedata.unidata_version)
