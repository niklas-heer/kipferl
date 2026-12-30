# behaviour: builtins.int.keeps-values-over-64-bits
# known-failure: an int has at most 64 bits
# known-signature: OverflowError: integer overflow: the result does not fit in a 64-bit int
values = [int("9223372036854775807") + 1, int("2") ** 100, -(int("7") ** 40), (int("2") ** 200) // 3, (int("2") ** 90) % 1000007]
for value in values:
    print(value, hex(value), value == value + 1)
print(sum(values), int("123456789012345678901234567890") - 1)
