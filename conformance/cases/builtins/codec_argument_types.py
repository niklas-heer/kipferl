# behaviour: builtins.bytes.decode.needs-text-as-the-encoding
# behaviour: builtins.bytearray.decode.needs-text-as-the-encoding
# behaviour: builtins.str.encode.needs-text-as-the-encoding
for value in (None, 5, b"ascii"):
    for call in (lambda: b"a".decode(value), lambda: bytearray(b"a").decode(errors=value), lambda: "a".encode(value), lambda: b"a".decode("ascii", value)):
        try:
            print(call())
        except TypeError as error:
            print(error)
