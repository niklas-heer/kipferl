# behaviour: __future__.annotations.keeps-annotations-as-text
from __future__ import annotations, print_function


def join(left: Missing, right: list[int] = [1]) -> Text:
    return left, right


class Point:
    x: Unknown[1 + 1] = 0


print(join(1), join.__annotations__, Point.__annotations__, Point.x)
print("a", "b", sep="-", end="!\n")
