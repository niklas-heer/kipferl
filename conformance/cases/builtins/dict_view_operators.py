# behaviour: builtins.dict.keys-and-items-behave-like-sets
def attempt(operation):
    try:
        print(operation())
    except Exception as error:
        print(type(error).__name__, error)


stock = dict(apple=3, pear=[1])
keys, values, items = stock.keys(), stock.values(), stock.items()
attempt(lambda: sorted(keys ^ {"pear", "plum"}))
attempt(lambda: sorted("ab" | keys))
attempt(lambda: {"apple", "fig"} - keys)
attempt(lambda: items & [("apple", 3)])
attempt(lambda: items & {"pear": [1]}.items())
attempt(lambda: items ^ {"pear": [1]}.items())
attempt(lambda: [keys <= {"apple", "pear", "fig"}, keys > {"apple"}, keys == ["apple", "pear"]])
attempt(lambda: items == {"pear": [1], "apple": 3}.items())
attempt(lambda: [("apple", 3) in items, ("apple", 4) in items, "apple" in items, 3 in values])
attempt(lambda: [keys.isdisjoint(["fig"]), keys.isdisjoint(iter(["pear"]))])
attempt(lambda: [list(reversed(keys)), list(reversed(values))])
attempt(lambda: values - [3])
attempt(lambda: keys - 5)
attempt(lambda: keys < ["apple"])
attempt(lambda: keys[0])
attempt(lambda: next(keys))
attempt(lambda: hash(keys))
attempt(lambda: type(keys)())
attempt(lambda: [] in keys)
