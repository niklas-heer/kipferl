"""Signal handlers and timers, as in CPython.

Handlers run between two steps of the program, with the signal number and the
current frame. Signal numbers are plain integers.
"""

from collections.abc import Callable
from types import FrameType
from typing import Any, Optional, Union

_Handler = Union[Callable[[int, Optional[FrameType]], Any], int, None]

class ItimerError(OSError): ...

SIG_DFL: int
SIG_IGN: int
NSIG: int
ITIMER_REAL: int
ITIMER_VIRTUAL: int
ITIMER_PROF: int
SIGABRT: int
SIGALRM: int
SIGBUS: int
SIGCHLD: int
SIGCONT: int
SIGFPE: int
SIGHUP: int
SIGILL: int
SIGINT: int
SIGIO: int
SIGKILL: int
SIGPIPE: int
SIGPROF: int
SIGQUIT: int
SIGSEGV: int
SIGSTOP: int
SIGSYS: int
SIGTERM: int
SIGTRAP: int
SIGTSTP: int
SIGTTIN: int
SIGTTOU: int
SIGURG: int
SIGUSR1: int
SIGUSR2: int
SIGVTALRM: int
SIGWINCH: int
SIGXCPU: int
SIGXFSZ: int

def signal(signalnum: int, handler: _Handler, /) -> _Handler: ...
def getsignal(signalnum: int, /) -> _Handler: ...
def default_int_handler(signalnum: int, frame: Optional[FrameType], /) -> None: ...
def raise_signal(signalnum: int, /) -> None: ...
def alarm(seconds: int, /) -> int: ...
def pause() -> None: ...
def setitimer(which: int, seconds: float, interval: float = 0.0, /) -> tuple[float, float]: ...
def getitimer(which: int, /) -> tuple[float, float]: ...
def strsignal(signalnum: int, /) -> Optional[str]: ...
def valid_signals() -> set[int]: ...
