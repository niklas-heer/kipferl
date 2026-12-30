# behaviour: array.array.reads-bytes-as-machine-values
# behaviour: array.array.frombytes.appends-machine-values
from array import array

raw = bytes([1, 0, 0, 0, 255, 255, 255, 255, 0, 0, 128, 63, 0, 0, 0, 0])
for typecode in "bBhHiIlqfd":
    items = array(typecode, [1])
    items.frombytes(raw)
    print(items, array(typecode, raw) == items[1:], array(typecode, bytearray(raw)) == items[1:])
    print(array(typecode, items.tobytes()) == items or typecode in "fd", len(items.tobytes()))
    for size in (0, 1, 3, 5, 9):
        try:
            print(array(typecode, b"\1" * size))
        except ValueError as error:
            print(size, error)
print(array("L", b"\1" + b"\0" * 7), array("u", b"a\0\0\0\xfc\0\0\0"))
items = array("i")
items.frombytes(array("b", [1, 0, 0, 0]))
print(items)
for value in ("abc", 5, [1], None, array("i", [5])):
    try:
        items.frombytes(value)
    except TypeError as error:
        print(error)
items.extend(b"\1\2")
print(items)
