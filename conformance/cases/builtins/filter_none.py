# behaviour: builtins.filter.none-keeps-true-values
print(list(filter(None, [0, 1, "", "a", None, [], [0]])))
