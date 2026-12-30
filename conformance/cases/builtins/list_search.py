# behaviour: builtins.list.index-and-count
values = list((1, 2, 1, 3, "a", float("nan")))
print(values.index(1), values.index(1, 1), values.index(3, -4), values.index("a", 0, 99), values.count(1), values.count(True), values.count(7), values.index(values[5]))
for arguments in [(1, 1, 2), (7,), ("b",), (1, 3), (1, "a")]:
    try:
        print(values.index(*arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
