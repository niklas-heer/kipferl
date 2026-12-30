# behaviour: builtins.bytearray.slice-is-a-bytearray
data = bytearray(b"abcdef")
part = data[1:4]
print(type(part).__name__, type(data[::2]).__name__, repr(part))
part.append(120)
print(part, data)
