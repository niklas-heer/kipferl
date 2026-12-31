# behaviour: syntax.Yield.a-generator-has-a-name-that-can-change
import types


def show(generator):
    print(generator.__name__, generator.__qualname__, repr(generator).split(" at 0x")[0])


def outer():
    def inner():
        yield 1

    return inner


function = outer()
generator = function()
show(generator)
print(list(generator))
show(generator)

# Each generator has its own names. The function keeps its names.
other = function()
other.__name__ = "short"
show(other)
other.__qualname__ = "a much longer name than before: \u00e9"
show(other)
show(generator)
print(function.__name__, function.__qualname__)

# A new name of the function is for the generators that it makes from then on.
function.__name__ = "renamed"
function.__qualname__ = "Class.renamed"
show(generator)
later = function()
show(later)
function.__qualname__ = "again"
show(later)

for value in (None, 3, b"bytes", ["list"]):
    for name in ("__name__", "__qualname__"):
        try:
            setattr(later, name, value)
        except TypeError as error:
            print(error)
show(later)

values = (value for value in [1])
show(values)
print(list(values))
print(types.GeneratorType.__name__, types.GeneratorType.__qualname__, type(values).__name__)
