# behaviour: builtins.RecursionError.nested-c-calls-have-their-own-limit
# timeout: 30
import sys


def nested(wrap, depth):
    value = wrap(None)
    for _ in range(depth - 1):
        value = wrap(value)
    return value


def outcome(action):
    try:
        action()
    except RecursionError as error:
        print(type(error).__name__, error)
        return "stopped"
    return "finished"


WRAPS = {
    "list": lambda value: [value],
    "tuple": lambda value: (value,),
    "dict": lambda value: {1: value},
}

for limit in [1000, 20000]:
    sys.setrecursionlimit(limit)
    for name, wrap in WRAPS.items():
        for depth in [9900, 10001]:
            left = nested(wrap, depth)
            right = nested(wrap, depth)
            print(name, depth)
            print(outcome(lambda: repr(left)))
            print(outcome(lambda: str(left)))
            print(outcome(lambda: f"{left}"))
            print(outcome(lambda: "%s" % (left,)))
            print(outcome(lambda: left == right))
            print(outcome(lambda: left != right))
            print(outcome(lambda: [left].index(right)))
