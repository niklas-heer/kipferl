# behaviour: builtins.bytes.hex.groups-digits-with-a-separator
# behaviour: builtins.bytes.fromhex.reads-pairs-of-digits
# behaviour: builtins.bytearray.hex.groups-digits-with-a-separator
# behaviour: builtins.bytearray.fromhex.reads-pairs-of-digits
for kind in (bytes, bytearray):
    value = kind(b"\x01\xab\xcd\xef\x10")
    print(value.hex(), value.hex(":"), value.hex("-", 2), value.hex(b" ", -2), value.hex(sep="_", bytes_per_sep=3), value.hex(":", 0), kind(b"").hex(":"))
    print(kind.fromhex("01 ab CD"), kind.fromhex(" 0a\n0b "), kind.fromhex(""))
    for call in (lambda: value.hex("::"), lambda: value.hex(""), lambda: value.hex("\xe9"), lambda: value.hex(5), lambda: kind.fromhex("0"), lambda: kind.fromhex("0 1"), lambda: kind.fromhex("zz"), lambda: kind.fromhex("012"), lambda: kind.fromhex(b"01")):
        try:
            print(call())
        except (TypeError, ValueError) as error:
            print(type(error).__name__, error)
