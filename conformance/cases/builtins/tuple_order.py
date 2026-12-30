# behaviour: builtins.tuple.ordering-by-first-difference
def outcome(action):
    try:
        return action()
    except TypeError as error:
        print(type(error).__name__, error)
        return "stopped"


PAIRS = [
    ((), ()),
    ((), (1,)),
    ((1, 9), (2,)),
    ((1, 2), (1, 2, 0)),
    ((1, (2, 3)), (1, (2, 4))),
    ((1, None), (1, None)),
    ((None, 1), (None, 2)),
    ((1, None), (1, 2)),
    ((1,), [1]),
]
for left, right in PAIRS:
    print(outcome(lambda: left < right), outcome(lambda: left <= right))
    print(outcome(lambda: left > right), outcome(lambda: left >= right))

print(tuple("ab") < tuple("b"), tuple("ab") < tuple("abc"))
print(sorted([(2, "b"), (1, "z"), (1, "a"), ()]))
print(sorted([("a", None, 1), ("b", None, 0)], reverse=True))
