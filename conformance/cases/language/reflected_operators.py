# behaviour: syntax.BitAnd.calls-rand-of-the-right-operand
# behaviour: syntax.BitOr.calls-ror-of-the-right-operand
# behaviour: syntax.BitXor.calls-rxor-of-the-right-operand
# behaviour: syntax.LShift.calls-rlshift-of-the-right-operand
# behaviour: syntax.RShift.calls-rrshift-of-the-right-operand
# behaviour: syntax.MatMult.calls-rmatmul-of-the-right-operand
import operator


class Right:
    def __rand__(self, left):
        return ("and", left)

    def __ror__(self, left):
        return ("or", left)

    def __rxor__(self, left):
        return ("xor", left)

    def __rlshift__(self, left):
        return ("lshift", left)

    def __rrshift__(self, left):
        return ("rshift", left)

    def __rmatmul__(self, left):
        return ("matmul", left)

    def __radd__(self, left):
        return ("add", left)


class Declines:
    def __and__(self, right):
        return NotImplemented

    def __rand__(self, left):
        return NotImplemented


right = Right()
declines = Declines()
for left in [1, True, 2.5, None, "s", [1], (1,), {1}, {}]:
    print(left & right, left | right, left ^ right, left << right, left >> right, left @ right)
print((declines & right)[0], (declines | right)[0], 1 + right, operator.and_(1, right), operator.or_(1, right))
value = 6
value &= right
print(value)
for left, other in [(1, declines), (declines, 1), (1, "x"), (None, 1), ({1}, 1), ({1}, [2])]:
    try:
        print(left & other)
    except TypeError as error:
        print(type(error).__name__, len(error.args))
