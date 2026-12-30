# behaviour: builtins.int.to_bytes.has-a-length-of-one-and-big-as-defaults
# behaviour: builtins.int.to_bytes.refuses-a-number-that-does-not-fit
# behaviour: builtins.int.from_bytes.reads-bytes-and-lists-of-numbers
print((5).to_bytes(), (258).to_bytes(2), (258).to_bytes(4, "little"), (-2).to_bytes(3, "big", signed=True), (0).to_bytes(0))
print((258).to_bytes(length=2, byteorder="little", signed=False), True.to_bytes(2, "big"), (-(2**62)).to_bytes(10, "big", signed=True))
print(int.from_bytes(b"\x01\x02"), int.from_bytes(b"\x01\x02", "little"), int.from_bytes(b"\xff\xfe", "big", signed=True))
print(int.from_bytes(bytearray(b"\x7f"), byteorder="big"), int.from_bytes([1, 0], "big"), int.from_bytes(b""), int.from_bytes(b"\x00" * 20 + b"\x05"))
print(bool.from_bytes(b"\x01", "big"), bool.from_bytes(b"\x00", "big"), int.from_bytes(b"\xff" * 12, "big", signed=True))
calls = [
    lambda: (256).to_bytes(1, "big"),
    lambda: (-1).to_bytes(1, "big"),
    lambda: (128).to_bytes(1, "big", signed=True),
    lambda: (1).to_bytes(-1, "big"),
    lambda: (1).to_bytes(1, "middle"),
    lambda: (1).to_bytes("1", "big"),
    lambda: int.from_bytes(b"a", "middle"),
    lambda: int.from_bytes("a", "big"),
    lambda: int.from_bytes([256], "big"),
    lambda: int.from_bytes(5, "big"),
]
for call in calls:
    try:
        print(call())
    except (TypeError, ValueError, OverflowError) as error:
        print(type(error).__name__, error)
