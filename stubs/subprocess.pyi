"""Run other programs, as in CPython.

Output is never cut off. result["stdout"] still works for this release and
gives a DeprecationWarning; use result.stdout. The options user, group and
extra_groups raise NotImplementedError. pipesize has no effect.
"""

from collections.abc import Callable, Collection, Mapping, Sequence
from os import PathLike
from types import TracebackType
from typing import IO, Any, Optional, Union

_Path = Union[str, bytes, PathLike]
_Args = Union[_Path, Sequence[_Path]]
_File = Optional[Union[int, IO[Any]]]

PIPE: int
STDOUT: int
DEVNULL: int

class SubprocessError(Exception): ...

class CalledProcessError(SubprocessError):
    returncode: int
    cmd: Any
    output: Any
    stdout: Any
    stderr: Any
    def __init__(self, returncode: int, cmd: Any, output: Any = None, stderr: Any = None) -> None: ...

class TimeoutExpired(SubprocessError):
    cmd: Any
    timeout: float
    output: Any
    stdout: Any
    stderr: Any
    def __init__(self, cmd: Any, timeout: float, output: Any = None, stderr: Any = None) -> None: ...

class CompletedProcess:
    args: Any
    returncode: int
    stdout: Any
    stderr: Any
    def __init__(self, args: Any, returncode: int, stdout: Any = None, stderr: Any = None) -> None: ...
    def check_returncode(self) -> None: ...

class Popen:
    args: Any
    stdin: Optional[IO[Any]]
    stdout: Optional[IO[Any]]
    stderr: Optional[IO[Any]]
    pid: int
    returncode: Any
    def __init__(
        self, args: _Args, bufsize: int = -1, executable: Optional[_Path] = None, stdin: _File = None, stdout: _File = None,
        stderr: _File = None, preexec_fn: Optional[Callable[[], Any]] = None, close_fds: bool = True, shell: bool = False,
        cwd: Optional[_Path] = None, env: Optional[Mapping[str, str]] = None, universal_newlines: Optional[bool] = None,
        startupinfo: None = None, creationflags: int = 0, restore_signals: bool = True, start_new_session: bool = False,
        pass_fds: Collection[int] = (), *, encoding: Optional[str] = None, errors: Optional[str] = None,
        text: Optional[bool] = None, umask: int = -1, process_group: Optional[int] = None,
    ) -> None: ...
    def poll(self) -> Optional[int]: ...
    def wait(self, timeout: Optional[float] = None) -> int: ...
    def communicate(self, input: Any = None, timeout: Optional[float] = None) -> tuple[Any, Any]: ...
    def send_signal(self, sig: int) -> None: ...
    def terminate(self) -> None: ...
    def kill(self) -> None: ...
    def __enter__(self) -> "Popen": ...
    def __exit__(self, exc_type: Optional[type[BaseException]], value: Optional[BaseException],
                 traceback: Optional[TracebackType]) -> None: ...

def run(
    args: _Args, bufsize: int = -1, executable: Optional[_Path] = None, stdin: _File = None, stdout: _File = None,
    stderr: _File = None, preexec_fn: Optional[Callable[[], Any]] = None, close_fds: bool = True, shell: bool = False,
    cwd: Optional[_Path] = None, env: Optional[Mapping[str, str]] = None, universal_newlines: Optional[bool] = None,
    startupinfo: None = None, creationflags: int = 0, restore_signals: bool = True, start_new_session: bool = False,
    pass_fds: Collection[int] = (), *, input: Any = None, capture_output: bool = False, timeout: Optional[float] = None,
    check: bool = False, encoding: Optional[str] = None, errors: Optional[str] = None,
    text: Optional[bool] = None, umask: int = -1, process_group: Optional[int] = None,
) -> CompletedProcess: ...
def call(
    args: _Args, bufsize: int = -1, executable: Optional[_Path] = None, stdin: _File = None, stdout: _File = None,
    stderr: _File = None, preexec_fn: Optional[Callable[[], Any]] = None, close_fds: bool = True, shell: bool = False,
    cwd: Optional[_Path] = None, env: Optional[Mapping[str, str]] = None, universal_newlines: Optional[bool] = None,
    startupinfo: None = None, creationflags: int = 0, restore_signals: bool = True, start_new_session: bool = False,
    pass_fds: Collection[int] = (), *, timeout: Optional[float] = None, encoding: Optional[str] = None, errors: Optional[str] = None,
    text: Optional[bool] = None, umask: int = -1, process_group: Optional[int] = None,
) -> int: ...
def check_call(
    args: _Args, bufsize: int = -1, executable: Optional[_Path] = None, stdin: _File = None, stdout: _File = None,
    stderr: _File = None, preexec_fn: Optional[Callable[[], Any]] = None, close_fds: bool = True, shell: bool = False,
    cwd: Optional[_Path] = None, env: Optional[Mapping[str, str]] = None, universal_newlines: Optional[bool] = None,
    startupinfo: None = None, creationflags: int = 0, restore_signals: bool = True, start_new_session: bool = False,
    pass_fds: Collection[int] = (), *, timeout: Optional[float] = None, encoding: Optional[str] = None, errors: Optional[str] = None,
    text: Optional[bool] = None, umask: int = -1, process_group: Optional[int] = None,
) -> int: ...
def check_output(
    args: _Args, bufsize: int = -1, executable: Optional[_Path] = None, stdin: _File = None, stdout: _File = None,
    stderr: _File = None, preexec_fn: Optional[Callable[[], Any]] = None, close_fds: bool = True, shell: bool = False,
    cwd: Optional[_Path] = None, env: Optional[Mapping[str, str]] = None, universal_newlines: Optional[bool] = None,
    startupinfo: None = None, creationflags: int = 0, restore_signals: bool = True, start_new_session: bool = False,
    pass_fds: Collection[int] = (), *, input: Any = None, timeout: Optional[float] = None, encoding: Optional[str] = None, errors: Optional[str] = None,
    text: Optional[bool] = None, umask: int = -1, process_group: Optional[int] = None,
) -> Any: ...
def getoutput(cmd: str, *, encoding: Optional[str] = None, errors: Optional[str] = None) -> str: ...
def getstatusoutput(cmd: str, *, encoding: Optional[str] = None, errors: Optional[str] = None) -> tuple[int, str]: ...
def list2cmdline(seq: Sequence[_Path]) -> str: ...
