# behaviour: builtins.repr.escapes-lone-surrogates-and-the-last-characters
# behaviour: builtins.str.isprintable.agrees-with-repr
for start in (0, 0x0300, 0x0600, 0x1700, 0x2000, 0x3000, 0xA900, 0xD700, 0xDF00, 0xFE00, 0xFF00, 0x1F600, 0x323B0, 0xE0100, 0xF0000, 0x10FF00):
    text = "".join(map(chr, range(start, start + 0x100)))
    print(hex(start), repr(text).encode("ascii", "backslashreplace"))
print("\u200b".isprintable(), "a\u3042".isprintable(), "".isprintable(), "a\udcff".isprintable())
print(repr("\udcff").encode(), ["\u200b", ("\x85",)], {"\u2028": "\U000e0001"}, "%r" % "\xad", f"{chr(0x3000)!r}")
