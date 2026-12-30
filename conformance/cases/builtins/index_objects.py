# behaviour: builtins.list.index-objects-as-positions
class Position:
    def __init__(self, value):
        self.value = value

    def __index__(self):
        return self.value


one = Position(1)
for values in ["aä€", b"abc", [1, 2, 3], (1, 2, 3)]:
    print(values[one], values[one:], values[:one], values[:: Position(-1)], values[True], values[False:True])
    for wrong in [1.0, None, "a"]:
        try:
            values[wrong]
        except TypeError as error:
            print(error)
        try:
            values[wrong or 0.5 :]
        except TypeError as error:
            print(error)
numbers = list((1, 2, 3))
numbers[one] = 20
numbers[True] += 1
numbers.insert(one, 15)
numbers.insert(2**40, 99)
numbers.insert(-(2**40), 0)
print(numbers, numbers.pop(one), numbers.pop(False), numbers)
del numbers[one]
print(numbers)
for attempt in [lambda: numbers.pop(2**32), lambda: numbers.pop(-9), lambda: [].pop(), lambda: numbers.__delitem__(2**32), lambda: numbers.__setitem__(2**32, 1)]:
    try:
        attempt()
    except IndexError as error:
        print(type(error).__name__, error.args)
print("aäb".find("b", one), "ä".center(Position(5), "*"), "ä".zfill(Position(3)), bytes([one, True]))
