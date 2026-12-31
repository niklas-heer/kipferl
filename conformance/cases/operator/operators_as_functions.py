# behaviour: operator.eq.compares-values
# behaviour: operator.lt.orders-values
# behaviour: operator.ge.orders-values
# behaviour: operator.add.joins-or-adds
# behaviour: operator.mul.repeats-or-multiplies
# behaviour: operator.not_.gives-a-bool
# behaviour: operator.is_.compares-identity
# behaviour: operator.truediv.always-gives-a-fraction
import operator

both = [1]
pairs = [(1, 1.0), ("a", "b"), ([1], [1, 2]), (True, 0), (both, both), ((1,), [1]), ("a", 1), (0, 0), ("ab", 2), (7, -2)]
for function in (operator.eq, operator.lt, operator.ge, operator.add, operator.mul, operator.truediv):
    for left, right in pairs:
        try:
            print(function.__name__, repr(function(left, right)))
        except (TypeError, ZeroDivisionError) as error:
            print(function.__name__, type(error).__name__, error)
print(operator.is_(both, both), operator.is_(both, [1]), operator.not_([]), operator.not_("a"), operator.not_(None))
