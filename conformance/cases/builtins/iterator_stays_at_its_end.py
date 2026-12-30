# behaviour: builtins.iter.the-end-is-final
# A container that grows after its iterator ended does not start the iterator again.
import collections


def ended_then_grown(name, container, grow):
    iterator = iter(container)
    print(name, list(iterator), end=" ")
    grow()
    print(list(iterator), next(iterator, "end"))


numbers = [1]
ended_then_grown("list", numbers, lambda: numbers.append(2))
table = {"a": 1}
ended_then_grown("dict", table, lambda: table.update(b=2))
unique = {1}
ended_then_grown("set", unique, lambda: unique.add(2))
letters = collections.Counter("a")
ended_then_grown("Counter", letters, lambda: letters.update("b"))

backwards = reversed(numbers)
print(list(backwards))
numbers.append(3)
print(list(backwards))

items = iter(table.items())
values = iter(table.values())
print(len(list(items)), len(list(values)))
table["c"] = 3
print(next(items, "end"), next(values, "end"))
