# behaviour: builtins.isinstance.asks-the-class-attribute-too
from collections.abc import Sized


class Pretender:
    @property
    def __class__(self):
        return dict


one = Pretender()
print(isinstance(one, dict), isinstance(one, Pretender), isinstance(one, Sized))
print(one.__class__.__name__, type(one).__name__)
