# behaviour: builtins.id.stable-for-the-same-object
number, text, thing = 5, "text", object()
values = [number, text, thing, None, True, 1.5, len, int, (), print, 2**40]
print([type(id(value)) is int for value in values])
print([id(value) == id(value) for value in values])

other = number
print(id(other) == id(number))
print(len({id(1), id(2), id(3)}), id(True) != id(False), id(None) != id(1))
print(id(1) != id(True), id([]) is not None, id(len) != id(print))

seen = {id(value): value for value in values}
print(len(seen) == len(values), seen[id(number)], seen[id(None)])
