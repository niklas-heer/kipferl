# behaviour: builtins.dict.views-show-later-changes
table = dict(a=1)
keys, values, items = table.keys(), table.values(), table.items()
table["b"] = 2
print(list(keys), list(values), list(items))
