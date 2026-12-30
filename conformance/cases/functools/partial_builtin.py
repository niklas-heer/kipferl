# behaviour: functools.partial.binds-keywords-of-builtins
from functools import partial

print(partial(int, base=2)("101"), partial(sorted, key=len)(["ccc", "a", "bb"]), partial(round, ndigits=1)(2.345))
