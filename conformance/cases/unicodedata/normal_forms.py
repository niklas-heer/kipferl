# behaviour: unicodedata.normalize.composes-and-decomposes
# behaviour: unicodedata.normalize.sorts-marks-by-their-class
# behaviour: unicodedata.normalize.calculates-hangul
# behaviour: unicodedata.is_normalized.compares-with-the-form
# profiles: full
import unicodedata
from binascii import crc32

FORMS = ("NFC", "NFD", "NFKC", "NFKD")
texts = (
    "Cr\u00e8me br\u00fbl\u00e9e", "e\u0301\u0323", "\u1e9b\u0323", "a\u05ae\u0300", "\u0958\u2126\u212b", "\ufb01\u00b2\u00bd\uff21\ufdfa",
    "\ud55c\uae00", "\u1112\u1161\u11ab", "\uac00\u11a7\u11a8", "\u0344\u0345", "a\ud800\u0301", "\u0301\u0301", "\U0001d15e\U0001f600", "",
)
for text in texts:
    print(ascii(text), [ascii(unicodedata.normalize(form, text)) for form in FORMS], [unicodedata.is_normalized(form, text) for form in FORMS])
for form in FORMS:
    for start, step in ((0xA0, 7), (0x900, 11), (0x1E00, 5), (0x3041, 13), (0xAC00, 97), (0xF900, 11), (0x1D15E, 9), (0x2F800, 7)):
        data = unicodedata.normalize(form, "|".join([chr(code) for code in range(start, start + 0x200 * step // 5, step)]))
        print(form, hex(start), len(data), crc32(data.encode("utf-8")))
for form, text in (("NFX", "a"), ("nfc", "a"), ("NFX", ""), ("NFC", 1), (1, "a")):
    try:
        print(repr(unicodedata.normalize(form, text)))
    except Exception as error:
        print(type(error).__name__, error.args)
