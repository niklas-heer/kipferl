# behaviour: syntax.Yield.repr-has-the-qualified-name
# The text of a generator names its function by `__qualname__`, before, while and after it runs.
def show(generator):
    print(repr(generator).split(" at 0x")[0])


def numbers(end):
    yield from range(end)


class Shelf:
    def books(self):
        yield "Dune"


def outer():
    def inner():
        yield 1

    return inner()


def running():
    show(current)
    yield 1


generator = numbers(2)
show(generator)
print(next(generator))
show(generator)
print(list(generator))
show(generator)

closed = outer()
show(closed)
print(next(closed))
closed.close()
show(closed)

current = running()
print(list(current))

shelf = Shelf().books()
show(shelf)
print(list(shelf))
values = (value for value in [1])
show(values)
print(list(values))
show(numbers(**{"end": 1}))

numbers.__qualname__ = "count"
show(numbers(1))
