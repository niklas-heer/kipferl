# behaviour: atexit.register.runs-lifo-with-args-and-unregister
import atexit


def show(label, *args, **kwargs):
    print(label, args, sorted(kwargs.items()))


returned = atexit.register(show, "first", 1, tag="a")
print("returned:", returned is show)


@atexit.register
def decorated():
    print("decorated")


class MatchByKey:
    def __init__(self, key, label):
        self.key = key
        self.label = label

    def __eq__(self, other):
        return isinstance(other, MatchByKey) and self.key == other.key

    def __call__(self):
        print("callable:", self.label)


atexit.register(MatchByKey(1, "drop-1"))
atexit.register(MatchByKey(2, "keep"))
atexit.register(MatchByKey(1, "drop-2"))
atexit.unregister(MatchByKey(1, "probe"))

try:
    atexit.register(123)
except TypeError as error:
    print("non-callable:", type(error).__name__, error)

print("main-done")
