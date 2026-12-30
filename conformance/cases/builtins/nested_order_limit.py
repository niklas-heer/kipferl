# behaviour: builtins.RecursionError.ordering-nested-sequences
def nested(wrap, depth):
    value = wrap(1)
    for _ in range(depth - 1):
        value = wrap(value)
    return value


def outcome(action):
    try:
        return action()
    except RecursionError as error:
        print(type(error).__name__, error)
        return "stopped"


for wrap in [lambda value: [value], lambda value: (value,)]:
    for depth in [9900, 10001]:
        left = nested(wrap, depth)
        right = nested(wrap, depth)
        print(outcome(lambda: left < right))
        print(outcome(lambda: left <= right))
        print(outcome(lambda: left > right))
        print(outcome(lambda: left >= right))
