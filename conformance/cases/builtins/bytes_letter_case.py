# behaviour: builtins.bytes.changes-and-tests-only-ascii-letters
# behaviour: builtins.bytearray.changes-and-tests-only-ascii-letters
TESTS = ("isalnum", "isalpha", "isascii", "isdigit", "islower", "isspace", "istitle", "isupper")
for kind in (bytes, bytearray):
    for data in (b"", b"abc", b"ABC", b"aB1", b"123", b" \t\n\x0b", b"Hello World", b"it's 3rd x", b"\xe4\xc4", b"\x7f\x80"):
        value = kind(data)
        print(value.upper(), value.lower(), value.swapcase(), value.capitalize(), value.title())
        print(*[getattr(value, name)() for name in TESTS])
    print(kind(b"ab").center(7), kind(b"ab").center(7, b"*"), kind(b"ab").ljust(5, b"."), kind(b"ab").rjust(5), kind(b"ab").rjust(1))
    print(kind(b"-7").zfill(5), kind(b"+7").zfill(2), kind(b"").zfill(2), kind(b"a\tbc\td\n\te").expandtabs(), kind(b"a\tb").expandtabs(3))
