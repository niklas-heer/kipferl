# behaviour: functools.singledispatch.picks-by-the-first-argument
from functools import singledispatch


class Animal:
    pass


class Cat(Animal):
    pass


@singledispatch
def describe(value, verbose=False):
    return f"something {value!r}"


@describe.register
def _describe_int(value: int, verbose=False):
    return f"int {value} {verbose}"


@describe.register(list)
def _describe_list(value, verbose=False):
    return "list of " + ", ".join([describe(item) for item in value])


@describe.register(Animal)
def _describe_animal(value, verbose=False):
    return type(value).__name__


print(describe(5, verbose=True), describe("x"), describe([1, "a"]), describe(Cat()), describe(None))
print(describe.dispatch(list) is _describe_list, describe.dispatch(Cat) is _describe_animal, describe.__name__)
print(sorted([kind.__name__ for kind in describe.registry]))
