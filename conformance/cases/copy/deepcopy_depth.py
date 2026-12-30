# behaviour: copy.deepcopy.recursion-limit
import copy
import sys


class Node:
    def __init__(self, child):
        self.child = child


def nested(wrap, depth):
    value = wrap(None)
    for _ in range(depth - 1):
        value = wrap(value)
    return value


def outcome(value):
    try:
        copy.deepcopy(value)
    except RecursionError as error:
        print(type(error).__name__, error)
        return "stopped"
    return "finished"


# The recursion limit applies, because deepcopy is a Python function.
for limit, levels in [(1000, [450, 550]), (3000, [1400, 1600])]:
    sys.setrecursionlimit(limit)
    for wrap in [lambda value: [value], lambda value: (value,), lambda value: {1: value}]:
        for depth in levels:
            print(limit, depth, outcome(nested(wrap, depth)))
    for depth in levels:
        print(limit, depth // 2, outcome(nested(Node, depth // 2)))
