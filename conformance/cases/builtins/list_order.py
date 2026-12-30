# behaviour: builtins.list.ordering-by-first-difference
def outcome(action):
    try:
        return action()
    except TypeError as error:
        print(type(error).__name__, error)
        return "stopped"


PAIRS = [
    ([], []),
    ([], [1]),
    ([1], [2]),
    ([1, 9], [2]),
    ([1, 2], [1, 2, 0]),
    ([1, [2, 3]], [1, [2, 4]]),
    (["b"], ["a", "c"]),
    ([1, None], [1, None]),
    ([None, 1], [None, 2]),
    ([1, None], [1, 2]),
    ([1], (1,)),
    ([1], "a"),
]
for left, right in PAIRS:
    print(outcome(lambda: left < right), outcome(lambda: left <= right))
    print(outcome(lambda: left > right), outcome(lambda: left >= right))

print(list("ab") < list("b"), list("ab") < list("abc"))
print(sorted([[3], [1, 2], [], [1]]))
print(max([[1, 2], [1, 3], [0, 9]]), min([[1, 2], [1, 3], [0, 9]]))


class Odd:
    def __eq__(self, other):
        return False

    def __lt__(self, other):
        return "less"

    def __gt__(self, other):
        return "greater"


print([1, Odd()] < [1, Odd()], [1, Odd()] > [1, Odd()])


class Shrinks:
    def __eq__(self, other):
        del items[:]
        return True


items = [Shrinks(), 1, 2]
print(items == [0, 1, 2], items)
items = [Shrinks(), 1, 2]
print(items < [0, 1, 2], items)
