# behaviour: types.UnionType.members-and-text
# behaviour: types.UnionType.equal-in-any-order
# behaviour: types.UnionType.refuses-other-operands
import types


class Shape:
    pass


Number = int | float
print(Number, None | int, Shape | None, Number | None | int, int | int, bool | Number)
print(type(Number) is types.UnionType, type(Number), Number.__args__, (int | None).__args__)
print(Number == float | int, Number == int, Number != (int | str), hash(Number) == hash(float | int), {Number: "n"}[float | int])
for action in (lambda: int | 5, lambda: "int" | int, lambda: Number | "str", lambda: None | None, lambda: types.UnionType(), lambda: Number()):
    try:
        print(action())
    except TypeError as error:
        print(type(error).__name__, error)
