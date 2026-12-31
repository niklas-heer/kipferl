# behaviour: collections.OrderedDict.nested-2000-levels-deep
# known-failure: repr and == of these classes are Python code, which stops at the recursion limit
# known-signature: RecursionError: maximum recursion depth exceeded
# known-when: the containers are nested hundreds of levels deep
from collections import OrderedDict, defaultdict, deque


def nested(wrap):
    value = wrap(1)
    for _ in range(2000):
        value = wrap(value)
    return value


for wrap in [
    lambda value: deque([value]),
    lambda value: OrderedDict(a=value),
    lambda value: defaultdict(int, {1: value}),
]:
    print(len(repr(nested(wrap))))
    print(nested(wrap) == nested(wrap))
