# behaviour: builtins.int.accepts-the-base-by-name
from functools import partial

print(int("ff", base=16), int("ff", 16), int("-101", base=2), int(" 17 ", base=8))
print(int("0x1f", base=16), int("0X1F", 16), int("0b11", 2), int("0o17", 8), int("-0x_1f", 16))
print(int("0x1f", 0), int("0b11", 0), int("0o17", 0), int("12", 0), int("0", 0), int("z", 36), int("1_0", 7))
print(partial(int, base=2)("101"))
for text, base in [("2", 2), ("0x", 16), ("0x0x1", 16), ("0x1f", 10), ("ff", 1), ("ff", 37), ("0b2", 0), ("012", 0), ("", 16)]:
    try:
        print(int(text, base=base))
    except ValueError as error:
        print(type(error).__name__, error.args)
