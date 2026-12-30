# behaviour: builtins.bytes.zero-bytes-inside
values = [b"a\0b", b"a\0c", b"a", b"\0", b"", b"b", b"a\0", b"a\0\0", b"abc"]
for left in map(bytes, values):
    print(left, len(left), [left in right for right in values], [left == right for right in values], [left != right for right in values])
    print([left + right for right in values], left * 2, list(left), left[::-1], left.decode() + "|", left.hex())
print(0 in b"abc", b"\0" in b"abc", b"c" in b"ab\0c", 99 in b"ab\0c")
print(len(set(values)))
numbers = {value: index for index, value in enumerate(values)}
print(numbers, [numbers[value] for value in values], b"a\0d" in numbers, numbers.get(b"a\0b\0"))
data = bytearray(b"a\0b")
print(data, len(data), b"\0b" in data, 0 in data, data == b"a\0b", data == b"a\0c", bytes(data), bytearray(b"a\0c") == data)
