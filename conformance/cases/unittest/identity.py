# behaviour: unittest.TestCase.assertIs.names-and-message
# behaviour: unittest.TestCase.assertIsNot.names-and-message
# behaviour: unittest.TestCase.assertIsNone.names-and-message
# behaviour: unittest.TestCase.assertIsNotNone.names-and-message
import unittest

case = unittest.TestCase()


def check(call):
    try:
        print(call())
    except AssertionError as error:
        print(error)


class Broken:
    def __repr__(self):
        raise ValueError("no text")


item = []
for one, other in (item, item), (item, []):
    check(lambda: case.assertIs(expr1=one, expr2=other))
    check(lambda: case.assertIs(one, other, msg="why"))
    check(lambda: case.assertIsNot(expr1=one, expr2=other))
    check(lambda: case.assertIsNot(one, other, msg="why"))
for value in None, 3:
    check(lambda: case.assertIsNone(obj=value))
    check(lambda: case.assertIsNone(value, msg="why"))
    check(lambda: case.assertIsNotNone(obj=value))
    check(lambda: case.assertIsNotNone(value, msg="why"))
try:
    case.assertIsNone(Broken())
except AssertionError as error:
    print(str(error).partition(" object at ")[0])
