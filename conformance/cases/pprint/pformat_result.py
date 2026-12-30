# behaviour: pprint.pformat.returns-text
# profiles: full
from pprint import pformat

print(repr(pformat([1, "a", None])), repr(pformat({"b": 1, "a": 2})))
print(repr(pformat(["a" * 10, "b" * 10], width=20)))
print(pformat([1234567, -10000, 12, 1.5], underscore_numbers=True))
