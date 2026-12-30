# behaviour: builtins.dict.views-show-later-changes
# known-failure: a view of a dict is an iterator and cannot be read after the dict has changed
# known-signature: RuntimeError: dictionary modified during iteration
table = dict(a=1)
keys, values, items = table.keys(), table.values(), table.items()
table["b"] = 2
print(list(keys), list(values), list(items))
