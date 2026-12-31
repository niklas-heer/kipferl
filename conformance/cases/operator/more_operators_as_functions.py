# behaviour: operator.ne.is-true-for-different-values
# behaviour: operator.gt.orders-values
# behaviour: operator.le.orders-values
# behaviour: operator.sub.takes-away
# behaviour: operator.attrgetter.follows-dots-and-takes-several-names
# behaviour: functools.reduce.goes-from-left-to-right
import functools
import operator

for function in (operator.ne, operator.gt, operator.le, operator.sub):
    for left, right in ((1, 1.0), ("b", "a"), ({1, 2}, {1}), (2, True), (None, None), ((1, 2), (1,))):
        try:
            print(function.__name__, repr(function(left, right)))
        except TypeError as error:
            print(function.__name__, error)


class Node:
    def __init__(self, name, next=None):
        self.name = name
        self.next = next


chain = Node("a", Node("b", Node("c")))
print(operator.attrgetter("name")(chain), operator.attrgetter("next.next.name", "name")(chain))
print([node.name for node in sorted([chain, chain.next.next, chain.next], key=operator.attrgetter("name"), reverse=True)])
try:
    operator.attrgetter("next.missing")(chain)
except AttributeError as error:
    print(type(error).__name__, error)
print(functools.reduce(operator.sub, [10, 1, 2]), functools.reduce(operator.sub, [1, 2], 10), functools.reduce(operator.sub, [], "start"), functools.reduce(operator.sub, [5]))
print(functools.reduce(lambda left, right: f"({left}{right})", "abc"))
try:
    functools.reduce(operator.sub, [])
except TypeError as error:
    print(error)
