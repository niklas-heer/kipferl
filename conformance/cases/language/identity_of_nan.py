# behaviour: builtins.float.each-new-nan-is-another-object
# behaviour: builtins.complex.each-new-nan-is-another-object
import copy
import math


def has(items, value):
    return value in items


first, second = float("nan"), float("nan")
print(first is first, first is second, has([first], first), has([second], first), has((first, second), second))
print(len({first, second}), len({first, first}), {first: 1, second: 2, first: 3}[second])
print([first, second].index(second), [first, second, first].count(first))
print([first] == [first], [first] == [second], (first, 1) == (first, 1), {1: first} == {1: second})
print([first] != [first], [first] < [first], [first] <= [first])

infinity = float("inf")
difference = infinity - infinity
print(has([infinity - infinity], difference), has([difference], difference), has([difference], difference + 1))
print(math.nan is math.nan, has([math.nan], math.nan), has({math.nan}, first))
print(float(first) is first, copy.deepcopy([first]) == [first], sorted([first]) == [first], [*[first]] == [first])


class Point:
    pass


one, two = Point(), Point()
one.x = first
two.x = second
print(one.x is one.x, one.x == one.x, one.__dict__ == two.__dict__, one.__dict__ == {"x": first})


def keep(value=first, *rest, **named):
    return value, rest, named


print(keep()[0] is first, keep(1, first) == (1, (first,), {}), keep(x=first)[2] == {"x": first})
print(hash(first) == hash(first), hash((first,)) == hash((first,)), id(first) == id(first), id(first) == id(second))
many = {float("nan"): number for number in range(500)}
print(len(many), sum(has(many, key) for key in many), len(set(many)))
left, right = complex(first, 0), complex(first, 0)
print(has([left], left), has([right], left), len({left, right, left}), left is left)
print({first} == {first}, {first} & {second}, len({first} | {second}), min([first, 1.0]) is first)
print(repr(first), first == first, first != first, -has([0.0], 0.0), has([1.0], 1), has([1], True))
