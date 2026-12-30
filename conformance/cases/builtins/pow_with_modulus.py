# behaviour: builtins.pow.inverse-for-a-modulus
print(pow(2, -1, 7), pow(3, -2, 11), pow(-3, -1, 7), pow(3, -1, -7), pow(2, 3, -5), pow(2, 0, 1), pow(True, 2, 3))
for arguments in [(2, -1, 4), (2, 3, 0), (2.0, 3, 5)]:
    try:
        pow(*arguments)
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
