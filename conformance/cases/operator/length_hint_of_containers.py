# behaviour: operator.length_hint.uses-the-length
import operator


class Lines:
    def __len__(self):
        return 3


for value in ("é", [1], (1,), {1, 2}, {1: 2}, b"ab", frozenset({1}), range(4), Lines()):
    print(type(value).__name__, operator.length_hint(value), operator.length_hint(value, 7))
