# behaviour: syntax.BoolOp.gives-the-deciding-operand
# behaviour: syntax.BoolOp.stops-at-the-deciding-operand
# behaviour: syntax.UnaryOp.not-binds-weaker-than-comparisons
# behaviour: syntax.UnaryOp.asks-the-object
def ask(value):
    print("ask", repr(value))
    return value


def combine(a, b, c):
    print(repr(ask(a) or ask(b) or ask(c)))
    print(repr(ask(a) and ask(b) and ask(c)))
    print(repr(ask(a) or ask(b) and ask(c)))
    print(repr((ask(a) or ask(b)) and ask(c)))
    print(not a == b, not a, not not c)


combine(0, "", [])
combine(1, "a", {})
combine(None, "used", 5)
combine(3, 0, "end")


class Money:
    def __init__(self, amount):
        self.amount = amount

    def __neg__(self):
        return Money(-self.amount)

    def __pos__(self):
        return "plus"

    def __invert__(self):
        return ["inverted", self.amount]


print((-Money(3)).amount, +Money(1), ~Money(2), -(-Money(4)).amount)
print(-2**2, (-2) ** 2, 2**-1, ~5, -True, +False, - -3)
for value in ("a", None, []):
    try:
        print(-value)
    except TypeError as error:
        print(error)
