# behaviour: builtins.dict.growing-in-a-loop-is-an-error
table = dict(a=1, b=2)
for name in table.keys():
    table[name] = 0
print(table)
for read in [table.keys, table.values, table.items]:
    try:
        for _ in read():
            table[len(table)] = 1
    except RuntimeError as error:
        print(type(error).__name__, error)
