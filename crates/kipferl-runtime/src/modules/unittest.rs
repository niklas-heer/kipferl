use kipferl_pocketpy_sys as ffi;

use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r"
class SkipTest(Exception):
    pass

class TestResult:
    def __init__(self):
        import sys
        self._original_stdout = sys.stdout
        self._original_stderr = sys.stderr
        self.testsRun = 0
        self.failures = []
        self.errors = []
        self.skipped = []
        self.expectedFailures = []
        self.unexpectedSuccesses = []

    def wasSuccessful(self):
        return len(self.failures) == 0 and len(self.errors) == 0

class _AssertRaisesContext:
    def __init__(self, expected):
        self.expected = expected

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc_value, traceback):
        if exc_type is None:
            raise AssertionError('did not raise')
        if isinstance(exc_value, self.expected):
            self.exception = exc_value
            return True
        return False

def _mark_skip(func, active, reason):
    if active:
        func.__unittest_skip__ = True
        func.__unittest_skip_why__ = reason
    return func

class _SkipDecorator:
    def __init__(self, active, reason):
        self.active = active
        self.reason = reason

    def __call__(self, func):
        return _mark_skip(func, self.active, self.reason)

def skip(reason):
    return _SkipDecorator(True, reason)

def skipIf(condition, reason):
    return _SkipDecorator(condition, reason)

def skipUnless(condition, reason):
    return _SkipDecorator(not condition, reason)

def expectedFailure(test_item):
    test_item.__unittest_expecting_failure__ = True
    return test_item

def _safe_repr(obj):
    try:
        return repr(obj)
    except Exception:
        return object.__repr__(obj)

class TestCase:
    def __init__(self, methodName='runTest'):
        self._testMethodName = methodName

    def fail(self, msg=None):
        raise AssertionError(msg or 'test failed')

    def _formatMessage(self, msg, standardMsg):
        if msg is None:
            return standardMsg
        return '%s : %s' % (standardMsg, msg)

    def assertTrue(self, expr, msg=None):
        if not expr: self.fail(msg)

    def assertFalse(self, expr, msg=None):
        if expr: self.fail(msg)

    def assertEqual(self, first, second, msg=None):
        if first != second: self.fail(msg)

    def assertNotEqual(self, first, second, msg=None):
        if first == second: self.fail(msg)

    def assertIs(self, expr1, expr2, msg=None):
        if expr1 is not expr2:
            self.fail(self._formatMessage(msg, '%s is not %s' % (_safe_repr(expr1), _safe_repr(expr2))))

    def assertIsNot(self, expr1, expr2, msg=None):
        if expr1 is expr2:
            self.fail(self._formatMessage(msg, 'unexpectedly identical: %s' % (_safe_repr(expr1),)))

    def assertIsNone(self, obj, msg=None):
        if obj is not None:
            self.fail(self._formatMessage(msg, '%s is not None' % (_safe_repr(obj),)))

    def assertIsNotNone(self, obj, msg=None):
        if obj is None:
            self.fail(self._formatMessage(msg, 'unexpectedly None'))

    def assertIn(self, member, container, msg=None):
        if member not in container: self.fail(msg)

    def assertNotIn(self, member, container, msg=None):
        if member in container: self.fail(msg)

    def assertIsInstance(self, obj, cls, msg=None):
        if not isinstance(obj, cls): self.fail(msg)

    def assertNotIsInstance(self, obj, cls, msg=None):
        if isinstance(obj, cls): self.fail(msg)

    def assertGreater(self, a, b, msg=None):
        if not a > b:
            self.fail(self._formatMessage(msg, '%s not greater than %s' % (_safe_repr(a), _safe_repr(b))))

    def assertLess(self, a, b, msg=None):
        if not a < b:
            self.fail(self._formatMessage(msg, '%s not less than %s' % (_safe_repr(a), _safe_repr(b))))

    def assertGreaterEqual(self, a, b, msg=None):
        if not a >= b:
            self.fail(self._formatMessage(msg, '%s not greater than or equal to %s' % (_safe_repr(a), _safe_repr(b))))

    def assertLessEqual(self, a, b, msg=None):
        if not a <= b:
            self.fail(self._formatMessage(msg, '%s not less than or equal to %s' % (_safe_repr(a), _safe_repr(b))))

    def assertAlmostEqual(self, first, second, places=None, msg=None, delta=None):
        if first == second:
            return
        if delta is not None and places is not None:
            raise TypeError('specify delta or places not both')
        diff = abs(first - second)
        if delta is not None:
            if diff <= delta:
                return
            limit = '%s delta' % _safe_repr(delta)
        else:
            if places is None:
                places = 7
            if round(diff, places) == 0:
                return
            limit = '%r places' % places
        self.fail(self._formatMessage(msg, '%s != %s within %s (%s difference)' % (
            _safe_repr(first), _safe_repr(second), limit, _safe_repr(diff))))

    def assertRaises(self, expected, *args, **kwargs):
        if len(args) == 0:
            return _AssertRaisesContext(expected)
        callable_obj = args[0]
        try:
            callable_obj(*args[1:], **kwargs)
        except expected:
            return None
        raise AssertionError('did not raise')

    def skipTest(self, reason):
        raise SkipTest(reason)

    def run(self, result=None):
        if result is None:
            result = TestResult()
        result.testsRun += 1
        method = getattr(self, self._testMethodName)
        original = getattr(type(self), self._testMethodName)
        if getattr(original, '__unittest_skip__', False):
            result.skipped.append(getattr(original, '__unittest_skip_why__', 'skipped'))
            return result
        expected = getattr(original, '__unittest_expecting_failure__', False)
        if hasattr(self, 'setUp'):
            self.setUp()
        succeeded = False
        try:
            method()
            succeeded = True
        except SkipTest:
            result.skipped.append('skipped')
        except AssertionError:
            if expected:
                result.expectedFailures.append('expectedFailure')
            else:
                result.failures.append('failure')
        except Exception:
            result.errors.append('error')
        if succeeded and expected:
            result.unexpectedSuccesses.append('unexpectedSuccess')
        if hasattr(self, 'tearDown'):
            self.tearDown()
        return result

class TestSuite:
    def __init__(self, tests=None):
        self._tests = [] if tests is None else list(tests)

    def addTest(self, test):
        self._tests.append(test)

    def countTestCases(self):
        return len(self._tests)

    def run(self, result):
        for test in self._tests:
            test.run(result)
        return result

class TestLoader:
    def loadTestsFromTestCase(self, test_case_class):
        suite = TestSuite()
        for name in dir(test_case_class):
            if name.startswith('test'):
                suite.addTest(test_case_class(name))
        return suite
";

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"unittest",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

#[expect(
    clippy::panic,
    reason = "Initialization runs before user code; failure to compile the checked-in compatibility source is a fatal runtime build defect."
)]
fn initialize(module: Value) {
    if !execute_inline_module!(module, "inline/unittest.rs#SOURCE", SOURCE) {
        // SAFETY: module initialization failed with a live PocketPy exception.
        unsafe { ffi::py_printexc() };
        panic!("embedded unittest module");
    }
}
