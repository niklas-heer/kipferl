# behaviour: builtins.bytes.membership-of-parts
data = b"ab\x00\xff"
print([part in data for part in [97, 0, 255, 1, True, b"a", b"b\x00", b"\x00\xff", b"", b"ba", b"ab\x00\xff\x00"]], b"" in b"", 0 in b"")
for wrong in ["a", None, 1.0, 256, -1]:
    try:
        wrong in data
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
print(all(bytes([number]) in bytes(range(256)) and number in bytes(range(256)) for number in range(256)))
