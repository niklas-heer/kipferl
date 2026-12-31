# behaviour: enum.Enum.mixes-with-str-and-int
# known-failure: a class cannot extend int, str, list and most other built-in types
# known-signature: TypeError: type 'str' is not an acceptable base type
# known-when: an enum also extends str, int or another built-in class
from enum import Enum


class How(str, Enum):
    INNER = "inner"
    OUTER = "outer"


class Size(int, Enum):
    SMALL = 1
    LARGE = 2


print(list(How), How.INNER == "inner", str(How.INNER), f"{How.INNER}", How("outer"), How.INNER.upper(), isinstance(How.INNER, str))
print(list(Size), Size.LARGE > 1, str(Size.SMALL), f"{Size.SMALL}", Size.SMALL + 1)
