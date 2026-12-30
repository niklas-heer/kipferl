# behaviour: builtins.float.reads-only-numbers
texts = ["1\n", " 1.5 ", "1_0", "1__0", "_1", "1_", "1_0.0_1", "1_e5", "1e1_0", "1._0", "1.", ".5", ".", "1e", "", "  ", "0x10", "nan(1)", "+-1", "-Infinity", "iNf", "1 2", "1\0", "1e400", "\u0661.\u0665", "\u00a01\u2003", "1d"]
for text in texts + [b" 2_0 ", bytearray(b"2.5"), b"x"]:
    for convert in (float, int):
        try:
            print(ascii(text), convert(text))
        except ValueError as error:
            print(ascii(text), type(error).__name__, ascii(error.args))
for text, base in [("0x_1f", 16), ("1_f", 16), ("0b11", 0), ("0b11", 16), ("012", 0), ("0_0", 0), ("-0o17", 0), ("z", 36), ("-8000000000000000", 16), ("9", 8)]:
    try:
        print(text, base, int(text, base))
    except ValueError as error:
        print(type(error).__name__, error)
