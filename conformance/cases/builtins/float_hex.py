# behaviour: builtins.float.hex.writes-the-exact-value
# behaviour: builtins.float.fromhex.reads-digits-with-a-binary-exponent
# behaviour: builtins.float.fromhex.rounds-half-to-even
numbers = [1.0, -0.5, 0.1, 1e300, 5e-324, 2.2250738585072014e-308, 0.0, -0.0, 3.141592653589793, float("inf"), float("-inf"), float("nan")]
for number in numbers:
    print(number.hex(), repr(float.fromhex(number.hex())))
texts = """0x1p3 0x1.8p0 1.8 0x.8 -0x1.5555555555555p-2 inf -inf nan Infinity 0x1.fffffffffffff8p0 0x1p-1074 0x1p-1075 0x1.8p-1075
0x1p1024 xyz 0x 0x1p 0x1.p3 +0X1P+3 0x1.00000000000008p0 0x1.000000000000081p0 0x1.00000000000018p0 0x0.0000000000001p-1022 1p3 ffp0
0x1p99999999999999999999 0x0p99999999999999999999 0x1p-99999999999999999999 0x1.fffffffffffff7p1023 0x1.fffffffffffff8p1023""".split()
for text in texts + ["", " 0x1p0\n", "0x1 p0"]:
    try:
        print(repr(text), repr(float.fromhex(text)))
    except (ValueError, OverflowError) as error:
        print(repr(text), type(error).__name__, error)
try:
    float.fromhex(5)
except TypeError as error:
    print(error)
