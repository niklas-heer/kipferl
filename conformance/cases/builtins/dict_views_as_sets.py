# behaviour: builtins.dict.keys-supports-set-operators
value = dict(a=1, b=2)
print(value.keys() - ["a"], value.keys() & {"b": 3}.keys(), sorted(value.keys() | {"c"}), value.keys() == {"a", "b"})
