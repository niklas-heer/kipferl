# behaviour: builtins.dict.pop.missing-key
table = {"a": 1}
print(table.pop("a"), table, table.pop("a", None), table.pop("a", 5))
for key in ["missing", 3, None, ("a", 1)]:
    try:
        table.pop(key)
    except KeyError as error:
        print(repr(error), error.args)
table["b"] = 2
try:
    table.pop([])
except TypeError as error:
    print(error)
