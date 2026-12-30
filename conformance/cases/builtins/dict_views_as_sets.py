# behaviour: builtins.dict.keys-supports-set-operators
# known-failure: a dict view has no set operators, use set(value) - other or a comprehension
# known-signature: TypeError: unsupported operand type(s) for '-': 'dict_iterator' and 'list'
value = dict(a=1, b=2)
print(value.keys() - ["a"], value.keys() & {"b": 3}.keys(), sorted(value.keys() | {"c"}), value.keys() == {"a", "b"})
