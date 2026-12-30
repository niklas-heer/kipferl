# behaviour: builtins.hex.takes-every-index
# behaviour: builtins.bin.takes-every-index
# behaviour: builtins.chr.takes-every-index
# behaviour: builtins.chr.checks-the-range
class Letter:
    def __index__(self):
        return 65


class Broken:
    def __index__(self):
        return "65"


for value in (True, False, Letter(), 0, -255, 2**62, -(2**62) - 2**62, 1.5, "a", None, Broken()):
    for function in (hex, bin, oct):
        try:
            print(function(value))
        except TypeError as error:
            print(error)
for value in (True, Letter(), 0x20AC, 0x10FFFF, 0x110000, -1, 2**40, 1.5, "a", None):
    try:
        print(ascii(chr(value)))
    except (TypeError, ValueError, OverflowError) as error:
        print(type(error).__name__, error)
for call in (lambda: hex(), lambda: bin(1, 2), lambda: chr()):
    try:
        print(call())
    except TypeError as error:
        print(error)
