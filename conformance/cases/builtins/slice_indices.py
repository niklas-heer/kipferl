# behaviour: builtins.slice.indices.gives-start-stop-step
class Index:
    def __init__(self, value):
        self.value = value

    def __index__(self):
        return self.value


bounds = [None, -9, -4, -1, 0, 2, 4, 9]
for length in (0, 1, 4):
    for step in (None, 1, 3, -1, -2, 9, -9):
        rows = [slice(start, stop, step).indices(length) for start in bounds for stop in bounds]
        print(length, step, rows)
        items = list(range(length))
        same = [items[slice(start, stop, step)] == [items[at] for at in range(*slice(start, stop, step).indices(length))]
                for start in bounds for stop in bounds]
        print(all(same))
print(slice(Index(1), Index(-1), Index(2)).indices(Index(8)), slice(True, 5).indices(True))
print(slice(-2**62, 2**62, 2**62).indices(2**62), slice(2**62, -2**62, -1).indices(5))
print(slice(5).indices.__name__, slice.indices(slice(2), 5))

wrong = [
    lambda: slice(1).indices(-1),
    lambda: slice(1).indices(Index(-3)),
    lambda: slice(1).indices("a"),
    lambda: slice(1).indices(1.5),
    lambda: slice(1).indices(None),
    lambda: slice(1).indices(),
    lambda: slice(1).indices(1, 2),
    lambda: slice(1, 2, 0).indices(4),
    lambda: slice("a", 2).indices(4),
    lambda: slice(1, 2.5).indices(4),
    lambda: slice(1, 2, "x").indices(4),
    lambda: slice("a", 2, 0).indices(-4),
    lambda: slice("a", 2, 0).indices(4),
]
for call in wrong:
    try:
        print(call())
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
