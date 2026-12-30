# behaviour: builtins.bytes.any-source
from array import array


class Custom:
    def __bytes__(self):
        return b"custom"


class Count:
    def __index__(self):
        return 2


def numbers():
    yield 1
    yield 255


for source in [bytearray(b"a\xffb"), bytearray(), b"abc", 3, 0, True, range(3), {7}, {8: 1}, numbers(), [1, True, Count()], (1, 2), Custom(), Count(), array("B", [1, 2]), array("H", [1, 2]), iter([5])]:
    value = bytes(source)
    print(type(value).__name__, value, len(value))
print(bytes("ä€", "utf-8"), bytes("a", encoding="utf-8"), bytes())
for wrong in ["a", 1.5, None, -1, [256], [-1], range(255, 258), ["a"], [1.0], [None], object]:
    try:
        bytes(wrong)
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
