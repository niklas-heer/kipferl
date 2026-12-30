# behaviour: builtins.bytearray.slice-is-a-bytearray
# known-failure: a slice of a bytearray is a bytes object
# known-signature: AttributeError: 'bytes' object has no attribute 'append'
# known-about: builtins.bytearray
data = bytearray(b"abcdef")
part = data[1:4]
print(type(part).__name__, type(data[::2]).__name__, repr(part))
part.append(120)
print(part, data)
