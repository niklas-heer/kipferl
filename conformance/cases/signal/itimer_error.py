# behaviour: signal.ItimerError.catches-only-errors-of-timers
# behaviour: signal.setitimer.raises-itimer-error
# behaviour: signal.getitimer.raises-itimer-error
import signal


def caught(function, *arguments):
    """Tell which handler takes the error."""
    try:
        function(*arguments)
    except signal.ItimerError as error:
        return "ItimerError", type(error) is signal.ItimerError, error.args, error.errno, str(error)
    except OSError as error:
        return "OSError", type(error).__name__, error.args


print(signal.ItimerError, signal.ItimerError.__name__, signal.ItimerError.__module__, signal.ItimerError.__bases__)
print(signal.ItimerError is OSError, issubclass(OSError, signal.ItimerError))
print(caught(open, "/no/such/file"))
print(caught(signal.setitimer, 99, 1.0))
print(caught(signal.setitimer, signal.ITIMER_REAL, -1))
print(caught(signal.getitimer, 99))
