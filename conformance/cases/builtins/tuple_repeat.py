# behaviour: builtins.tuple.repeats-with-star
print(tuple([1, 2]) * 2, 3 * ("a",), (1,) * 0, (1,) * -1, (1, 2) * True)


class Index:
    def __index__(self):
        return 2


items = (1, 2)
same = items
items *= 2
print(items, same, (3,) * Index(), Index() * (3,))
nested = ([],) * 2
nested[0].append(1)
print(nested)
for value in (1.5, "a", None, (1,)):
    try:
        items * value
    except TypeError as error:
        print(type(error).__name__, error)
