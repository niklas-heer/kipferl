# behaviour: builtins.RecursionError.deeply-nested-containers
def lists(tens):
    value = []
    for _ in range(tens):
        value = [[[[[[[[[[value]]]]]]]]]]
    return value


def dicts(tens):
    value = {}
    for _ in range(tens):
        value = {1: {1: {1: {1: {1: {1: {1: {1: {1: {1: value}}}}}}}}}}
    return value


def tuples(tens):
    value = ()
    for _ in range(tens):
        value = ((((((((((value,),),),),),),),),),)
    return value


def outcome(action):
    try:
        action()
    except RecursionError as error:
        return type(error).__name__
    return "finished"


for nest in [lists, dicts, tuples]:
    deep = nest(10000)
    other = nest(10000)
    print(outcome(lambda: repr(deep)))
    print(outcome(lambda: str(deep)))
    print(outcome(lambda: deep == other))
    print(outcome(lambda: deep != other))
    # The program goes on after each of these.
    print(len(repr(nest(20))))
    print(nest(20) == nest(20))

first = [1]
first.append(first)
second = [1]
second.append(second)
print(outcome(lambda: first == second))
print(first == first)
