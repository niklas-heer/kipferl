# behaviour: unittest.TestCase.assertAlmostEqual.places-and-delta
import unittest

case = unittest.TestCase()


def check(call):
    try:
        print(call())
    except (AssertionError, TypeError) as error:
        print(type(error).__name__, error)


check(lambda: case.assertAlmostEqual(1, 1.4, delta=0.5))
check(lambda: case.assertAlmostEqual(1, 2, delta=0.5))
check(lambda: case.assertAlmostEqual(1, 2, delta=0.5, msg="too far"))
check(lambda: case.assertAlmostEqual(1, 2, None, "too far", 0.5))
check(lambda: case.assertAlmostEqual(1, 2, None, None, 1))
check(lambda: case.assertAlmostEqual(1, 2, places=2, delta=0.5))
check(lambda: case.assertAlmostEqual(1, 1.00000001))
check(lambda: case.assertAlmostEqual(1, 1.001))
check(lambda: case.assertAlmostEqual(1, 1.001, places=2))
check(lambda: case.assertAlmostEqual(1, 1.1, 1))
check(lambda: case.assertAlmostEqual(1, 1.1, 1, "why"))
check(lambda: case.assertAlmostEqual(first=1, second=3))
check(lambda: case.assertAlmostEqual("a", "a"))
check(lambda: case.assertAlmostEqual("a", "b"))
