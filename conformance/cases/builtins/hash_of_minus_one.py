# behaviour: builtins.hash.gives-minus-two-for-minus-one
# known-failure: a __hash__ that returns -1 gives -1. CPython needs -1 for errors and gives -2
# known-signature: stdout line 1: expected '5 -2 -2', got '5 -1 -2'
# known-when: a __hash__ of your own returns -1
class Key:
    def __init__(self, value):
        self.value = value

    def __hash__(self):
        return self.value


print(hash(Key(5)), hash(Key(-1)), hash(Key(-2)))
