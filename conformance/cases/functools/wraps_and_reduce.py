# behaviour: functools.wraps.keeps-the-name-of-the-wrapped-function
from functools import reduce, wraps


def logged(function):
    @wraps(function)
    def wrapper(*args, **kwargs):
        """Wrapper."""
        print("calling", function.__name__)
        return function(*args, **kwargs)

    return wrapper


@logged
def add(left, right=1):
    """Add two numbers."""
    return left + right


add.unit = "m"
print(add(2, right=3), add.__name__, add.__doc__, add.__wrapped__(1), logged(add).unit)
print(reduce(lambda total, item: total * item, [1, 2, 3, 4]), reduce(max, [3, 9, 2], 5), reduce(add.__wrapped__, [], 7))
try:
    reduce(max, [])
except TypeError as error:
    print(error)
