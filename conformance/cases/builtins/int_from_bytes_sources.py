# behaviour: builtins.int.from_bytes.reads-the-items-of-an-object-with-an-index
# behaviour: builtins.int.from_bytes.asks-the-bytes-method-first


class Both:
    def __index__(self):
        return 3

    def __iter__(self):
        return iter([1, 2])


class Converts(Both):
    def __bytes__(self):
        return b"\x05"


class OnlyBytes:
    def __bytes__(self):
        return b"\x01\x00"


print(["a", "b", "c", "d"][Both()])
for source in (Both(), Converts(), OnlyBytes(), bytearray(b"\x02\x01"), (1, 1), range(2, 4)):
    print(int.from_bytes(source, "big"), int.from_bytes(source, "little"))
for source in ("ab", 5, [256]):
    try:
        print(int.from_bytes(source, "big"))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
