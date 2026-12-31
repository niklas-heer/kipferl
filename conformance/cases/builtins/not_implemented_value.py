# behaviour: builtins.NotImplemented.lets-the-other-operand-answer
class Metre:
    def __init__(self, value):
        self.value = value

    def __add__(self, other):
        return Metre(self.value + other.value) if type(other) is Metre else NotImplemented

    def __eq__(self, other):
        return self.value == other.value if type(other) is Metre else NotImplemented


class Other:
    def __radd__(self, left):
        return ["asked", type(left).__name__]


print((Metre(1) + Metre(2)).value, Metre(1) + Other(), Metre(1) == Metre(1), Metre(1) == 1, Metre(1) != 1)
print(repr(NotImplemented), Metre(1).__add__(5) is NotImplemented)
try:
    Metre(1) + 5
except TypeError as error:
    print(error)
