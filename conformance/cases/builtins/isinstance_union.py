# behaviour: builtins.isinstance.union-of-types
# behaviour: builtins.issubclass.union-of-types
from typing import Optional, Union


class Shape:
    pass


class Circle(Shape):
    pass


values = (1, "a", 1.5, None, True, Circle())
print([isinstance(value, int | str) for value in values])
print([isinstance(value, Shape | None) for value in values])
print([isinstance(value, (float, int | None)) for value in values])
print([isinstance(value, Union[int, str]) for value in values], [isinstance(value, Optional[Shape]) for value in values])
print(issubclass(bool, int | str), issubclass(float, int | str), issubclass(Circle, None | Shape), issubclass(int, Union[int, str]))
