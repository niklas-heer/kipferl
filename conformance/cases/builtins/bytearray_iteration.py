# behaviour: builtins.bytearray.iteration-and-membership
data = bytearray(b"a\x00\xff")
print(list(data), sum(data), [value for value in data], tuple(bytearray()), max(data), dict(enumerate(data)))
print(97 in data, 98 in data, b"\x00\xff" in data, b"b" in data, b"" in data, bytearray(b"a") in data)
for index, value in enumerate(data):
    data[index] = 255 - value
print(data, sorted(data), list(reversed(list(data))))
first, *rest = data
print(first, rest)
iterator = iter(data)
print(next(iterator), next(iterator), next(iterator), next(iterator, "end"))
try:
    300 in data
except ValueError as error:
    print(type(error).__name__, error.args)
