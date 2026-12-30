# behaviour: builtins.filter.none-keeps-true-values
# known-failure: filter(None, values) raises TypeError, use a comprehension with a condition
# known-signature: TypeError: 'NoneType' object is not callable
print(list(filter(None, [0, 1, "", "a", None, [], [0]])))
