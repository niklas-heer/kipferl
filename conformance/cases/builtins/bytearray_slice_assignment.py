# behaviour: builtins.bytearray.slices-can-be-assigned-and-deleted
TEXT = b"0123456789"
CHANGES = [
    (None, 3, None, b"xyz"), (None, 3, None, b""), (None, 3, None, b"something longer"), (2, 4, None, [1, 2, 3]),
    (5, 2, None, b"IN"), (100, None, None, b"end"), (-100, 2, None, bytearray(b"S")), (None, None, 2, b"abcde"),
    (None, None, 2, b"abc"), (None, None, 2, b""), (None, None, -1, b"abcdefghij"), (8, 2, -2, b"abc"),
    (None, 3, None, iter(range(4))), (None, 3, None, "abc"), (None, 3, None, 5), (None, 3, None, None),
    (None, 3, None, [300]), (None, None, 0, b"a"), ("a", None, None, b""),
]
for start, stop, step, value in CHANGES:
    data = bytearray(TEXT)
    try:
        data[start:stop:step] = value
        print(data)
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error, data)
for start, stop, step in ((2, 5, None), (None, None, 3), (None, None, -3), (None, None, None), (7, 2, None), (None, None, 0)):
    data = bytearray(TEXT)
    try:
        del data[start:stop:step]
        print(data)
    except ValueError as error:
        print(error, data)
for index in (0, -1, 20, "a"):
    data = bytearray(TEXT)
    try:
        del data[index]
        print(data)
    except (IndexError, TypeError) as error:
        print(type(error).__name__, error)
for index, value in ((-1, 65), (0, 256), (0, -1), (20, 1), ("a", 1), (0, "a")):
    data = bytearray(TEXT)
    try:
        data[index] = value
        print(data)
    except (IndexError, TypeError, ValueError) as error:
        print(type(error).__name__, error)
data = bytearray(TEXT)
data[:] = data
data[3:3] = data
del data[:6]
del data[:1]
data[1:1] = b"__"
data.append(33)
print(data, len(data), data[2:4], data[::-2])
