# behaviour: builtins.bytes.percent-formats-like-text
# behaviour: builtins.bytearray.percent-formats-like-text
class Packet:
    def __bytes__(self):
        return b"\xfe!"


for kind in (bytes, bytearray):
    print(kind(b"%d %s") % (1, b"x"), kind(b"%b|%5s|%-5s|%.1s") % (b"\xff", b"a", bytearray(b"b"), b"cd"), kind(b"%s") % Packet())
    print(kind(b"%05d|%-5d|%x|%X|%o|%#x|%+d") % (3, 4, 255, 255, 8, 16, 5), kind(b"%.2f") % 1.234, kind(b"%*d") % (5, 3))
    print(kind(b"%c%c") % (65, b"B"), kind(b"%a %r") % ("\xe4", b"x"), kind(b"100%%") % (), kind(b"%(a)s %(b)d") % {b"a": b"x", b"b": 4})
    for form, value in ((b"%s", "a"), (b"%b", 5), (b"%c", 300), (b"%c", b"ab"), (b"%d", (1, 2)), (b"%d %d", 1), (b"abc", 5), (b"%d", "a"), (b"%", 1)):
        try:
            print(kind(form) % value)
        except (TypeError, ValueError, OverflowError) as error:
            print(type(error).__name__, error)
