# behaviour: functools.lru_cache.remembers-recent-results
from functools import cache, lru_cache

calls = []


@lru_cache(maxsize=2)
def square(number, power=2):
    """Return a power."""
    calls.append(number)
    return number**power


print([square(n) for n in (1, 2, 1, 3, 1, 2)], calls, square.cache_info())
print(square(3, power=3), square(3, 3), square.cache_info().misses, square.__name__, square.__doc__)
square.cache_clear()
print(square.cache_info(), square.__wrapped__(4), square.cache_parameters())


@cache
def fibonacci(n):
    return n if n < 2 else fibonacci(n - 1) + fibonacci(n - 2)


@lru_cache
def plain(value):
    return value


print(fibonacci(80), fibonacci.cache_info(), plain("a"), plain.cache_info())


class Reader:
    @lru_cache(maxsize=None)
    def size(self, name):
        calls.append(name)
        return len(name)


reader = Reader()
print(reader.size("abc"), reader.size("abc"), calls[-1], calls.count("abc"))
try:
    square([1])
except TypeError as error:
    print(error)
