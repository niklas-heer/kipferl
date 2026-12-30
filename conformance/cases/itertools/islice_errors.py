# behaviour: itertools.islice.argument-errors
import itertools

attempts = [
    (5, 1),
    ([1], -1),
    ([1], "a"),
    ([1], -1, 2),
    ([1], 0, -2),
    ([1], 0, 1, 0),
    ([1], 0, 1, -1),
    ([1], 0, 1, "x"),
]
for arguments in attempts:
    try:
        print(itertools.islice(*arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error.args)
