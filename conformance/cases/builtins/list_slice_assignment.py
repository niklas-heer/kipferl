# behaviour: builtins.list.replaces-and-deletes-slices
class Clears:
    def __init__(self, items):
        self.items = items

    def __index__(self):
        self.items.clear()
        return 1


def clearing(items):
    items.clear()
    yield 5


numbers = [None, -9, -2, 0, 1, 3, 10**12]
steps = [None, 1, 2, -1, -3, 10**12, -(10**12)]
for start in numbers:
    for stop in numbers:
        row = []
        for step in steps:
            items = list(range(5))
            del items[start:stop:step]
            row.append(items)
            items = list(range(5))
            try:
                items[start:stop:step] = (letter for letter in "xy")
            except ValueError as error:
                items = str(error)
            row.append(items)
        print(start, stop, row)
items = [1, 2, 3]
items[1:1] = items
print(items)
items[:0], items[-1:] = "ab", [6]
print(items)
items[2:] += (7,)
print(items)
items[Clears(items) : 3] = [8]
print(items)
items = [1, 2, 3]
items[1:2] = clearing(items)
print(items)
for wrong in (3, None):
    try:
        items[0:1] = wrong
    except TypeError as error:
        print(type(error).__name__, error)
