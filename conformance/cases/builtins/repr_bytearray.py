# behaviour: builtins.bytearray.shows-its-bytes
print(repr(bytearray(b"x")))
print(bytearray(b"it's"), str(bytearray(b"a\"b")), f"{bytearray(b'')}", [bytearray(b"\xff\n")])
for value in range(256):
    print(bytearray([value]))
