# behaviour: builtins.dict.views-can-be-read-again
# known-failure: a view of a dict is an iterator, so it is empty after the first reading
# known-signature: stdout line 1: expected "['a', 'b'] ['a', 'b'] 2", got "['a', 'b'] [] 2"
table = dict(a=1, b=2)
for view in [table.keys(), table.values(), table.items()]:
    print(list(view), list(view), len(view))
