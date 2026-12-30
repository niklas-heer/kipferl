# behaviour: unittest.TestCase.assertGreater.names-and-message
# behaviour: unittest.TestCase.assertGreaterEqual.names-and-message
# behaviour: unittest.TestCase.assertLess.names-and-message
# behaviour: unittest.TestCase.assertLessEqual.names-and-message
import unittest

case = unittest.TestCase()


def check(call):
    try:
        print(call())
    except AssertionError as error:
        print(error)


for a, b in (1, 2), (2, 1), ("x", "x"):
    check(lambda: case.assertGreater(a=a, b=b))
    check(lambda: case.assertGreaterEqual(a=a, b=b))
    check(lambda: case.assertLess(a=a, b=b))
    check(lambda: case.assertLessEqual(a=a, b=b))
    check(lambda: case.assertGreater(a, b))
    check(lambda: case.assertGreater(a, b, "why"))
    check(lambda: case.assertGreaterEqual(a, b, msg="why"))
    check(lambda: case.assertLess(a, b, msg="why"))
    check(lambda: case.assertLessEqual(a, b, msg="why"))
