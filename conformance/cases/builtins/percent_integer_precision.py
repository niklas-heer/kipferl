# behaviour: builtins.str.__mod__.precision-of-an-integer-is-the-least-number-of-digits
for kind in "diuxXo":
    for flags in ("", "0", "-", "+", " ", "#", "+0"):
        texts = [f"%{flags}{size}{kind}" % number for size in (".0", ".2", "7.4", "2.3") for number in (0, 5, -255, True)]
        print(kind + flags, texts)
print("%.*d|%-*.*x|" % (3, 7, 6, 3, 10), "%.3d" % -1.5, "%.2c" % 65, "%.40d" % 1)
print(b"%.2x" % 0, bytearray(b"%#.4X") % 171, "%(n).3d" % {"n": 4})
