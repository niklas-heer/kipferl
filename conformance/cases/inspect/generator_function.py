# behaviour: inspect.isgeneratorfunction.functions-methods-and-partial-objects
import functools
import inspect


def numbers():
    yield 1


class Tree:
    def walk(self):
        yield self

    def size(self):
        return 0


print(list(numbers()), len(list(Tree().walk())), Tree().size())
for item in numbers, numbers(), Tree.walk, Tree().walk, Tree().size, Tree, functools.partial(numbers), 5, print:
    print(inspect.isgeneratorfunction(obj=item), inspect.isgeneratorfunction(item))
