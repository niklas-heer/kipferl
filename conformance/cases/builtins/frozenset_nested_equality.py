# behaviour: builtins.frozenset.nested-2000-levels-compare-equal
# known-failure: == of a set is Python code, which stops at the recursion limit
# known-signature: RecursionError: maximum recursion depth exceeded
def nested():
    value = frozenset([1])
    for _ in range(2000):
        value = frozenset([value])
    return value


print(nested() == nested())
