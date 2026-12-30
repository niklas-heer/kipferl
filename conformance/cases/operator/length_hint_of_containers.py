# behaviour: operator.length_hint.uses-the-length
# known-failure: length_hint() only knows str, list and tuple, and counts the bytes of a str. For everything else it gives the default, without an error
# known-signature: stdout line 1: expected 'str 1 1', got 'str 2 2'
import operator


class Lines:
    def __len__(self):
        return 3


for value in ("é", [1], (1,), {1, 2}, {1: 2}, b"ab", frozenset({1}), range(4), Lines()):
    print(type(value).__name__, operator.length_hint(value), operator.length_hint(value, 7))
