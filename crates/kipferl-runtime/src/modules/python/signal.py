from _signal import (alarm, default_int_handler, getitimer, getsignal, pause,
                     raise_signal, setitimer, signal, strsignal, NSIG)
import _signal

SIG_DFL = 0
SIG_IGN = 1
ITIMER_REAL = 0
ITIMER_VIRTUAL = 1
ITIMER_PROF = 2
ItimerError = OSError
if "SIGIO" in globals() and SIGIO != 23:
    SIGPOLL = SIGIO


def valid_signals():
    return {number for name, number in _signal.names}
