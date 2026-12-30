# behaviour: builtins.tuple.repeats-with-star
# known-failure: tuples cannot be repeated with *
# known-signature: TypeError: unsupported operand type(s) for '*': 'tuple' and 'int'
print(tuple([1, 2]) * 2, 3 * ("a",), (1,) * 0, (1,) * -1)
