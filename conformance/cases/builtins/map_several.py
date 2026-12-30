# behaviour: builtins.map.several-iterables
print(list(map(pow, range(4), [2, 2, 3])))
print(list(map(lambda *values: values, "ab", (1, 2, 3), range(5))))
