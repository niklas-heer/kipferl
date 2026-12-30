# behaviour: builtins.ord.takes-one-byte
print(ord(b"a"), ord(b"\xff"), ord(bytearray(b"\x00")), ord("a"), ord("\u20ac"), ord("\U0001f600"))
for value in (b"", b"ab", bytearray(b"ab"), "", "ab", 5, None, [1]):
    try:
        print(ord(value))
    except TypeError as error:
        print(error)
