# behaviour: builtins.dict.views-can-be-read-again
table = dict(a=1, b=2)
for view in [table.keys(), table.values(), table.items()]:
    print(list(view), list(view), len(view))
