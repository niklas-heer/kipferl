# behaviour: collections.deque.index.with-start-and-stop
import collections


class Index:
    def __init__(self, value):
        self.value = value

    def __index__(self):
        return self.value

    def __repr__(self):
        return f"Index({self.value})"


letters = collections.deque("xabcab")
letters.popleft()
calls = [
    ("b",), ("b", 0), ("b", 2), ("b", 2, 4), ("b", 2, 5), ("b", -1), ("b", -9, -3), ("b", -3, -1), ("a", 0, 0), ("a", 3, 1),
    ("a", Index(1)), ("a", 0, Index(1)), ("a", True), ("a", 99), ("a", 0, 99), ("b", -2**62, 2**62),
    ("a", None), ("a", 0, None), ("a", "x"), ("a", 1.5), ("a", 0, "x"), ("z",),
]
for arguments in calls:
    try:
        print(arguments, letters.index(*arguments))
    except (TypeError, ValueError) as error:
        print(arguments, type(error).__name__, error)
