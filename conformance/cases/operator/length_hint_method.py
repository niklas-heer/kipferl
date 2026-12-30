# behaviour: operator.length_hint.asks-the-object
import operator


class Lines:
    def __length_hint__(self):
        print("asked")
        return 12


print(operator.length_hint(Lines()), operator.length_hint(Lines(), 3), operator.length_hint([1, 2]))
