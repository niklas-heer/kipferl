# behaviour: functools.partial.binds-arguments-early
from functools import partial, partialmethod


def show(*args, **kwargs):
    return args, sorted(kwargs.items())


bound = partial(show, 1, key="a")
print(bound(2, other=3), bound(key="b"), bound.args, bound.keywords, bound.func is show)
nested = partial(bound, 5, extra=True)
print(nested(6), nested.args, list(map(partial(pow, 2), range(4))))
print(repr(partial(print, 1, sep="-"))[:18], callable(bound), partial(print, "x", end="!\n")())


class Cell:
    state = "off"

    def set_state(self, state):
        self.state = state

    turn_on = partialmethod(set_state, "on")


cell = Cell()
cell.turn_on()
print(cell.state)
try:
    partial(5)
except TypeError as error:
    print(error)
