# behaviour: builtins.slice.asks-for-step-then-start-then-stop
class Number:
    def __init__(self, name, value):
        self.name = name
        self.value = value

    def __index__(self):
        print(self.name, end=" ")
        return self.value


start, stop, step, zero = Number("start", 1), Number("stop", 3), Number("step", 1), Number("zero", 0)
bounds = slice(start, stop, step)
for value in ([1, 2, 3, 4], (1, 2, 3, 4), "abcd", b"abcd", range(9)):
    print(value[start:stop:step], value[bounds])
    print(value[start:stop])
    try:
        print(value[start:stop:zero])
    except ValueError as error:
        print(type(error).__name__, error)
numbers = [1, 2, 3, 4]
numbers[start:stop:step] = [5]
print(numbers)
del numbers[start:stop:step]
print(numbers)
