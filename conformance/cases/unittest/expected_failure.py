# behaviour: unittest.expectedFailure.marks-a-test
import unittest


class Tests(unittest.TestCase):
    def test_wrong(self):
        self.assertIs(1, 2)

    def test_right(self):
        pass

    marked_wrong = unittest.expectedFailure(test_item=test_wrong)
    marked_right = unittest.expectedFailure(test_right)


for name in "marked_wrong", "marked_right":
    result = unittest.TestResult()
    Tests(name).run(result)
    print(len(result.failures), len(result.expectedFailures), len(result.unexpectedSuccesses))
