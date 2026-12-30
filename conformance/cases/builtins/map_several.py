# behaviour: builtins.map.several-iterables
# known-failure: map() accepts only one iterable
# known-signature: TypeError: map() takes 2 positional arguments but 3 were given
print(list(map(pow, range(4), [2, 2, 3])))
print(list(map(lambda *values: values, "ab", (1, 2, 3), range(5))))
