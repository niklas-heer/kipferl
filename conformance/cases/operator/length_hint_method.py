# behaviour: operator.length_hint.asks-the-object
# known-failure: length_hint() never calls __length_hint__ and gives the default instead, without an error
# known-signature: stdout line 1: expected 'asked', got '0 3 2'
import operator


class Lines:
    def __length_hint__(self):
        print("asked")
        return 12


print(operator.length_hint(Lines()), operator.length_hint(Lines(), 3), operator.length_hint([1, 2]))
