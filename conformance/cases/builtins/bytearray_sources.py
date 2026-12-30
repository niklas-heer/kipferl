# behaviour: builtins.bytearray.any-source
class Count:
    def __index__(self):
        return 2


for source in [bytearray(b"a\xffb"), b"abc", 3, 0, True, range(3), {7}, [1, True, Count()], (1, 2), Count(), iter([5])]:
    value = bytearray(source)
    print(type(value).__name__, value, len(value))
print(bytearray("ä€", "utf-8"), bytearray("a", encoding="utf-8"), bytearray())
for wrong in ["a", 1.5, None, -1, [256], [-1], range(255, 258), ["a"], [1.0], [None], object]:
    try:
        bytearray(wrong)
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
