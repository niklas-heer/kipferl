# behaviour: pickle.dumps.recursion-limit
import pickle


def nested(wrap, depth):
    value = wrap(None)
    for _ in range(depth - 1):
        value = wrap(value)
    return value


def outcome(value):
    try:
        return pickle.loads(pickle.dumps(value)) == value
    except RecursionError as error:
        print(type(error).__name__, error)
        return "stopped"


for wrap, levels in [
    (lambda value: [value], [4900, 5100]),
    (lambda value: {1: value}, [4900, 5100]),
    (lambda value: (value,), [9900, 10100]),
]:
    for depth in levels:
        print(depth, outcome(nested(wrap, depth)))
