# behaviour: builtins.tuple.index.finds-the-first-equal-item
# behaviour: builtins.tuple.count.counts-equal-items
values = (1, "a", 1.0, True, None, (2,), 1)
print(values.count(1), values.count(None), values.count((2,)), values.count("z"))
print(values.index("a"), values.index(1), values.index(1, 1), values.index(1, -2), values.index((2,), 0, 6))
for arguments in (("z",), (1, 4, 6), ()):
    try:
        print(values.index(*arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
