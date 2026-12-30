# behaviour: inspect.signature.functions-with-given-arguments
import inspect
from functools import partial


def wide(a, b, c=3, *d, e, g=5, **h): ...


def strict(a, /, b, c, *, d): ...


print(wide(1, 2, e=3), strict(1, 2, 3, d=4))
for item in (
    partial(wide), partial(wide, 1), partial(wide, 1, 2, 3, 4), partial(wide, b=1), partial(wide, 1, b=1),
    partial(wide, e=1), partial(wide, z=1), partial(strict, 1, 2), partial(strict, d=1), partial(strict, 1, c=2),
    partial(partial(strict, 1), b=2),
):
    print(inspect.signature(item))
for item in partial(strict, 1, 2, 3, 4), partial(strict, 1, 2, b=3), partial(strict, x=1):
    try:
        print(inspect.signature(item))
    except ValueError as error:
        print(str(error).endswith("has incorrect arguments"))
