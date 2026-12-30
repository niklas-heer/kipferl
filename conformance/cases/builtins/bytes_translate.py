# behaviour: builtins.bytes.translate.maps-and-deletes-bytes
# behaviour: builtins.bytearray.translate.maps-and-deletes-bytes
for kind in (bytes, bytearray):
    table = kind.maketrans(b"abc", b"xyz")
    print(type(table).__name__, len(table), table[96:101])
    value = kind(b"abcabc\xff")
    print(value.translate(table), value.translate(None, b"b"), value.translate(table, delete=b"a"), value.translate(None))
    for call in (lambda: value.translate(b"short"), lambda: value.translate("x"), lambda: kind.maketrans(b"a", b""), lambda: kind.maketrans("a", b"b"), lambda: kind.maketrans(b"a")):
        try:
            print(call())
        except (TypeError, ValueError) as error:
            print(type(error).__name__, error)
