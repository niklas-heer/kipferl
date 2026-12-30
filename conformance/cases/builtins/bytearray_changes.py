# behaviour: builtins.bytearray.grows-and-shrinks-in-place
CALLS = [
    ("append", 65), ("append", 256), ("append", "a"), ("append",), ("extend", b"ab"), ("extend", [1, 2]), ("extend", iter((1, 2))),
    ("extend", "ab"), ("extend", 5), ("extend", [1, 500]), ("insert", 0, 65), ("insert", -1, 65), ("insert", 100, 65),
    ("insert", -100, 65), ("insert", 1, 300), ("insert", 1), ("pop",), ("pop", 0), ("pop", -2), ("pop", 10), ("pop", "a"),
    ("remove", 51), ("remove", 1), ("remove", 300), ("reverse",), ("clear",), ("clear", 1),
]
for name, *arguments in CALLS:
    data = bytearray(b"0123")
    try:
        print(name, getattr(data, name)(*arguments), data)
    except (IndexError, TypeError, ValueError) as error:
        print(name, type(error).__name__, error, data)
for value in (b"xy", bytearray(b"z"), [1], "a"):
    data = alias = bytearray(b"0123")
    try:
        data += value
    except TypeError as error:
        print(error)
    print(data, data is alias)
for count in (2, 0, -1, 1.5):
    data = alias = bytearray(b"0123")
    try:
        data *= count
    except TypeError as error:
        print(error)
    print(data, data is alias)
data = bytearray(b"0123")
print(data.pop(0), data.pop(), data)
data.reverse()
data += b"!"
other = data.copy()
other.append(100)
print(data, other, data is not data.copy(), bytes(other), data + b"d" == other, data * 2)
data.clear()
try:
    data.pop()
except IndexError as error:
    print(error)
