# behaviour: builtins.tuple.joins-with-plus
# known-failure: tuples cannot be joined with +
# known-signature: TypeError: unsupported operand type(s) for '+': 'tuple' and 'tuple'
print(tuple([1]) + (2, 3), () + (), ((1,),) + ("a",))
total = (1,)
total += (2,)
print(total, sum([(1,), (2, 3)], ()))
try:
    print((1,) + [2])
except TypeError as error:
    print(type(error).__name__, error.args)
