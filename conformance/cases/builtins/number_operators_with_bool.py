# behaviour: syntax.BinOp.takes-a-bool-as-a-number
values = [True, False, 3, -2, 0.5, 2.0]
for a in values:
    for b in values:
        print(a, b, a + b, a - b, a * b, a == b, a != b, a < b, a <= b, a > b, a >= b)
        if b:
            print(a / b, a // b, a % b, divmod(a, b))
        if (a or b > 0) and (a > 0 or b == int(b)):
            print(a**b)
for a in [True, False, 6]:
    for b in [True, False, 3]:
        print(a & b, a | b, a ^ b, a << b, a >> b)
