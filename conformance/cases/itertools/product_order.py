# behaviour: itertools.product.order-and-repeat
from itertools import product

print(list(product("AB", (1, 2, 3))))
print(list(product([0, 1], repeat=3)))
print(list(product("ab", [1], repeat=2)))
print(list(product()), list(product([1, 2], [])), list(product([1, 2], repeat=0)))
print(sum(1 for _ in product(range(7), range(5), range(3))))
for arguments, options in ((([1],), {"repeat": -1}), (([1],), {"times": 2}), ((1,), {}), (([1],), {"repeat": "2"})):
    try:
        print(product(*arguments, **options))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error.args)
