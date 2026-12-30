# behaviour: __future__.annotations.defers-evaluation
# known-failure: the __future__ module does not exist
# known-signature: ModuleNotFoundError: No module named '__future__'
from __future__ import annotations


def scale(value: Undefined, factor: list[Missing] = 2) -> Unknown:
    return value * factor


print(scale(3), scale(3, factor=4))
print(sorted(scale.__annotations__.items()))
