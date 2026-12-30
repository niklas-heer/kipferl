"""Subprocesses with accessible I/O streams.

Adapted from CPython 3.12; see LICENSE-PSF.txt. Starting a process, waiting
for it and moving data through its pipes are native functions.
"""

import os
import sys
import time

__all__ = ["Popen", "PIPE", "STDOUT", "call", "check_call", "getstatusoutput",
           "getoutput", "check_output", "run", "CalledProcessError", "DEVNULL",
           "SubprocessError", "TimeoutExpired", "CompletedProcess"]


def __getattr__(name):
    if name == "io":
        import io
        globals()["io"] = io
        return io
    if name == "signal":
        import signal
        globals()["signal"] = signal
        return signal
    if name == "warnings":
        import warnings
        globals()["warnings"] = warnings
        return warnings
    raise AttributeError("module %r has no attribute %r" % (__name__, name))

PIPE = -1
STDOUT = -2
DEVNULL = -3


class SubprocessError(Exception):
    pass


class CalledProcessError(SubprocessError):
    """Raised when run() is called with check=True and the process
    returns a non-zero exit status.

    Attributes:
      cmd, returncode, stdout, stderr, output
    """
    def __init__(self, returncode, cmd, output=None, stderr=None):
        super().__init__(returncode, cmd)
        self.returncode = returncode
        self.cmd = cmd
        self.output = output
        self.stderr = stderr

    def __str__(self):
        if self.returncode and self.returncode < 0:
            import signal
            try:
                return "Command '%s' died with %r." % (
                        self.cmd, signal.Signals(-self.returncode))
            except ValueError:
                return "Command '%s' died with unknown signal %d." % (
                        self.cmd, -self.returncode)
        else:
            return "Command '%s' returned non-zero exit status %d." % (
                    self.cmd, self.returncode)

    def _get_stdout(self):
        """Alias for output attribute, to match stderr"""
        return self.output

    def _set_stdout(self, value):
        self.output = value

    stdout = property(_get_stdout, _set_stdout)


class TimeoutExpired(SubprocessError):
    """This exception is raised when the timeout expires while waiting for a
    child process.

    Attributes:
        cmd, output, stdout, stderr, timeout
    """
    def __init__(self, cmd, timeout, output=None, stderr=None):
        super().__init__(cmd, timeout)
        self.cmd = cmd
        self.timeout = timeout
        self.output = output
        self.stderr = stderr

    def __str__(self):
        return ("Command '%s' timed out after %s seconds" %
                (self.cmd, self.timeout))

    def _get_stdout(self):
        return self.output

    def _set_stdout(self, value):
        self.output = value

    stdout = property(_get_stdout, _set_stdout)


def call(*popenargs, timeout=None, **kwargs):
    """Run command with arguments.  Wait for command to complete or
    for timeout seconds, then return the returncode attribute.

    The arguments are the same as for the Popen constructor.  Example:

    retcode = call(["ls", "-l"])
    """
    with Popen(*popenargs, **kwargs) as p:
        try:
            return p.wait(timeout=timeout)
        except:  # Including KeyboardInterrupt, wait handled that.
            p.kill()
            # We don't call p.wait() again as p.__exit__ does that for us.
            raise


def check_call(*popenargs, **kwargs):
    """Run command with arguments.  Wait for command to complete.  If
    the exit code was zero then return, otherwise raise
    CalledProcessError.  The CalledProcessError object will have the
    return code in the returncode attribute.

    The arguments are the same as for the call function.  Example:

    check_call(["ls", "-l"])
    """
    retcode = call(*popenargs, **kwargs)
    if retcode:
        cmd = kwargs.get("args")
        if cmd is None:
            cmd = popenargs[0]
        raise CalledProcessError(retcode, cmd)
    return 0


def check_output(*popenargs, timeout=None, **kwargs):
    r"""Run command with arguments and return its output.

    If the exit code was non-zero it raises a CalledProcessError.  The
    CalledProcessError object will have the return code in the returncode
    attribute and output in the output attribute.

    The arguments are the same as for the Popen constructor.  Example:

    >>> check_output(["ls", "-l", "/dev/null"])
    b'crw-rw-rw- 1 root root 1, 3 Oct 18  2007 /dev/null\n'

    The stdout argument is not allowed as it is used internally.
    To capture standard error in the result, use stderr=STDOUT.

    >>> check_output(["/bin/sh", "-c",
    ...               "ls -l non_existent_file ; exit 0"],
    ...              stderr=STDOUT)
    b'ls: non_existent_file: No such file or directory\n'

    There is an additional optional argument, "input", allowing you to
    pass a string to the subprocess's stdin.  If you use this argument
    you may not also use the Popen constructor's "stdin" argument, as
    it too will be used internally.  Example:

    >>> check_output(["sed", "-e", "s/foo/bar/"],
    ...              input=b"when in the course of fooman events\n")
    b'when in the course of barman events\n'

    By default, all communication is in bytes, and therefore any "input"
    should be bytes, and the return value will be bytes.  If in text mode,
    any "input" should be a string, and the return value will be a string
    decoded according to locale encoding, or by "encoding" if set. Text mode
    is triggered by setting any of text, encoding, errors or universal_newlines.
    """
    for kw in ('stdout', 'check'):
        if kw in kwargs:
            raise ValueError(f'{kw} argument not allowed, it will be overridden.')

    if 'input' in kwargs and kwargs['input'] is None:
        # Explicitly passing input=None was previously equivalent to passing an
        # empty string. That is maintained here for backwards compatibility.
        if kwargs.get('universal_newlines') or kwargs.get('text') or kwargs.get('encoding') \
                or kwargs.get('errors'):
            empty = ''
        else:
            empty = b''
        kwargs['input'] = empty

    return run(*popenargs, stdout=PIPE, timeout=timeout, check=True,
               **kwargs).stdout


class CompletedProcess:
    """A process that has finished running.

    This is returned by run().

    Attributes:
      args: The list or str args passed to run().
      returncode: The exit code of the process, negative for signals.
      stdout: The standard output (None if not captured).
      stderr: The standard error (None if not captured).
    """
    def __init__(self, args, returncode, stdout=None, stderr=None):
        self.args = args
        self.returncode = returncode
        self.stdout = stdout
        self.stderr = stderr

    def __repr__(self):
        args = ['args={!r}'.format(self.args),
                'returncode={!r}'.format(self.returncode)]
        if self.stdout is not None:
            args.append('stdout={!r}'.format(self.stdout))
        if self.stderr is not None:
            args.append('stderr={!r}'.format(self.stderr))
        return "{}({})".format(type(self).__name__, ', '.join(args))

    def check_returncode(self):
        """Raise CalledProcessError if the exit code is non-zero."""
        if self.returncode:
            raise CalledProcessError(self.returncode, self.args, self.stdout,
                                     self.stderr)

    # Kipferl 0.9 returned a dict. Goes away in the release after 0.10.
    def __getitem__(self, name):
        if name not in ("stdout", "stderr", "returncode"):
            raise KeyError(name)
        import warnings
        warnings.warn(
            "run() returns a CompletedProcess; use .%s instead of [%r]" % (name, name),
            DeprecationWarning, stacklevel=2)
        value = getattr(self, name)
        return b"" if value is None else value


def run(*popenargs,
        input=None, capture_output=False, timeout=None, check=False, **kwargs):
    """Run command with arguments and return a CompletedProcess instance.

    The returned instance will have attributes args, returncode, stdout and
    stderr. By default, stdout and stderr are not captured, and those attributes
    will be None. Pass stdout=PIPE and/or stderr=PIPE in order to capture them,
    or pass capture_output=True to capture both.

    If check is True and the exit code was non-zero, it raises a
    CalledProcessError. The CalledProcessError object will have the return code
    in the returncode attribute, and output & stderr attributes if those streams
    were captured.

    If timeout (seconds) is given and the process takes too long,
     a TimeoutExpired exception will be raised.

    There is an optional argument "input", allowing you to
    pass bytes or a string to the subprocess's stdin.  If you use this argument
    you may not also use the Popen constructor's "stdin" argument, as
    it will be used internally.

    By default, all communication is in bytes, and therefore any "input" should
    be bytes, and the stdout and stderr will be bytes. If in text mode, any
    "input" should be a string, and stdout and stderr will be strings decoded
    according to locale encoding, or by "encoding" if set. Text mode is
    triggered by setting any of text, encoding, errors or universal_newlines.

    The other arguments are the same as for the Popen constructor.
    """
    if input is not None:
        if kwargs.get('stdin') is not None:
            raise ValueError('stdin and input arguments may not both be used.')
        kwargs['stdin'] = PIPE

    if capture_output:
        if kwargs.get('stdout') is not None or kwargs.get('stderr') is not None:
            raise ValueError('stdout and stderr arguments may not be used '
                             'with capture_output.')
        kwargs['stdout'] = PIPE
        kwargs['stderr'] = PIPE

    with Popen(*popenargs, **kwargs) as process:
        try:
            stdout, stderr = process.communicate(input, timeout=timeout)
        except TimeoutExpired:
            process.kill()
            # communicate() already put the output so far into the exception.
            process.wait()
            raise
        except:  # Including KeyboardInterrupt, communicate handled that.
            process.kill()
            # We don't call process.wait() as .__exit__ does that for us.
            raise
        retcode = process.poll()
        if check and retcode:
            raise CalledProcessError(retcode, process.args,
                                     output=stdout, stderr=stderr)
    return CompletedProcess(process.args, retcode, stdout, stderr)


def list2cmdline(seq):
    """
    Translate a sequence of arguments into a command line
    string, using the same rules as the MS C runtime:

    1) Arguments are delimited by white space, which is either a
       space or a tab.

    2) A string surrounded by double quotation marks is
       interpreted as a single argument, regardless of white space
       contained within.  A quoted string can be embedded in an
       argument.

    3) A double quotation mark preceded by a backslash is
       interpreted as a literal double quotation mark.

    4) Backslashes are interpreted literally, unless they
       immediately precede a double quotation mark.

    5) If backslashes immediately precede a double quotation mark,
       every pair of backslashes is interpreted as a literal
       backslash.  If the number of backslashes is odd, the last
       backslash escapes the next double quotation mark as
       described in rule 3.
    """

    # See
    # http://msdn.microsoft.com/en-us/library/17w5ykft.aspx
    # or search http://msdn.microsoft.com for
    # "Parsing C++ Command-Line Arguments"
    result = []
    needquote = False
    for arg in map(os.fsdecode, seq):
        bs_buf = []

        # Add a space to separate this argument from the others
        if result:
            result.append(' ')

        needquote = (" " in arg) or ("\t" in arg) or not arg
        if needquote:
            result.append('"')

        for c in arg:
            if c == '\\':
                # Don't know if we need to double yet.
                bs_buf.append(c)
            elif c == '"':
                # Double backslashes.
                result.append('\\' * len(bs_buf)*2)
                bs_buf = []
                result.append('\\"')
            else:
                # Normal char
                if bs_buf:
                    result.extend(bs_buf)
                    bs_buf = []
                result.append(c)

        # Add remaining backslashes, if any.
        if bs_buf:
            result.extend(bs_buf)

        if needquote:
            result.extend(bs_buf)
            result.append('"')

    return ''.join(result)


def getstatusoutput(cmd, *, encoding=None, errors=None):
    """Return (exitcode, output) of executing cmd in a shell.

    Execute the string 'cmd' in a shell with 'check_output' and
    return a 2-tuple (status, output). The locale encoding is used
    to decode the output and process newlines.

    A trailing newline is stripped from the output.
    The exit status for the command can be interpreted
    according to the rules for the function 'wait'. Example:

    >>> import subprocess
    >>> subprocess.getstatusoutput('ls /bin/ls')
    (0, '/bin/ls')
    >>> subprocess.getstatusoutput('cat /bin/junk')
    (1, 'cat: /bin/junk: No such file or directory')
    >>> subprocess.getstatusoutput('/bin/junk')
    (127, 'sh: /bin/junk: not found')
    >>> subprocess.getstatusoutput('/bin/kill $$')
    (-15, '')
    """
    try:
        data = check_output(cmd, shell=True, text=True, stderr=STDOUT,
                            encoding=encoding, errors=errors)
        exitcode = 0
    except CalledProcessError as ex:
        data = ex.output
        exitcode = ex.returncode
    if data[-1:] == '\n':
        data = data[:-1]
    return exitcode, data

def getoutput(cmd, *, encoding=None, errors=None):
    """Return output (stdout or stderr) of executing cmd in a shell.

    Like getstatusoutput(), except the exit status is ignored and the return
    value is a string containing the command's output.  Example:

    >>> import subprocess
    >>> subprocess.getoutput('ls /bin/ls')
    '/bin/ls'
    """
    return getstatusoutput(cmd, encoding=encoding, errors=errors)[1]



class Popen:
    """ Execute a child program in a new process.

    For a complete description of the arguments see the Python documentation.

    Arguments:
      args: A string, or a sequence of program arguments.

      bufsize: supplied as the buffering argument to the open() function when
          creating the stdin/stdout/stderr pipe file objects

      executable: A replacement program to execute.

      stdin, stdout and stderr: These specify the executed programs' standard
          input, standard output and standard error file handles, respectively.

      preexec_fn: (POSIX only) An object to be called in the child process
          just before the child is executed.

      close_fds: Controls closing or inheriting of file descriptors.

      shell: If true, the command will be executed through the shell.

      cwd: Sets the current directory before the child is executed.

      env: Defines the environment variables for the new process.

      text: If true, decode stdin, stdout and stderr using the given encoding
          (if set) or the system default otherwise.

      universal_newlines: Alias of text, provided for backwards compatibility.

      startupinfo and creationflags (Windows only)

      restore_signals (POSIX only)

      start_new_session (POSIX only)

      process_group (POSIX only)

      group (POSIX only)

      extra_groups (POSIX only)

      user (POSIX only)

      umask (POSIX only)

      pass_fds (POSIX only)

      encoding and errors: Text mode encoding and error handling to use for
          file objects stdin, stdout and stderr.

    Attributes:
        stdin, stdout, stderr, pid, returncode
    """
    def __init__(self, args, bufsize=-1, executable=None,
                 stdin=None, stdout=None, stderr=None,
                 preexec_fn=None, close_fds=True,
                 shell=False, cwd=None, env=None, universal_newlines=None,
                 startupinfo=None, creationflags=0,
                 restore_signals=True, start_new_session=False,
                 pass_fds=(), *, user=None, group=None, extra_groups=None,
                 encoding=None, errors=None, text=None, umask=-1, pipesize=-1,
                 process_group=None):
        """Create new Popen instance."""
        self._sigint_wait_secs = 0.25  # 1/xkcd221.getRandomNumber()
        self._input = None
        self._transfer = None
        if bufsize is None:
            bufsize = -1  # Restore default
        if not isinstance(bufsize, int):
            raise TypeError("bufsize must be an integer")
        if startupinfo is not None:
            raise ValueError("startupinfo is only supported on Windows "
                             "platforms")
        if creationflags != 0:
            raise ValueError("creationflags is only supported on Windows "
                             "platforms")
        for name, value in (("user", user), ("group", group),
                            ("extra_groups", extra_groups)):
            if value is not None:
                raise NotImplementedError(
                    "Kipferl's subprocess does not support %s=" % name)
        if pass_fds and not close_fds:
            import warnings
            warnings.warn("pass_fds overriding close_fds.", RuntimeWarning)
            close_fds = True

        self.args = args
        self.stdin = None
        self.stdout = None
        self.stderr = None
        self.pid = None
        self.returncode = None
        self.encoding = encoding
        self.errors = errors
        self.pipesize = pipesize

        # Validate the combinations of text and universal_newlines
        if (text is not None and universal_newlines is not None
                and bool(universal_newlines) != bool(text)):
            raise SubprocessError("Cannot disambiguate when both text "
                                  "and universal_newlines are supplied but "
                                  "different. Pass one or the other.")
        self.text_mode = encoding or errors or text or universal_newlines
        self._encoding = encoding or "utf-8"
        self._errors = errors or "strict"

        line_buffering = False
        if self.text_mode and bufsize == 1:
            # line-buffered text mode; the binary buffer below it keeps its
            # default size
            line_buffering = True
            bufsize = -1

        if isinstance(args, (str, bytes)) or hasattr(args, "__fspath__"):
            args = [args]
        else:
            args = list(args)
        if shell:
            unix_shell = "/system/bin/sh" if hasattr(sys, "getandroidapilevel") else "/bin/sh"
            args = [unix_shell, "-c"] + args
            if executable:
                args[0] = executable
        if not args:
            raise IndexError("list index out of range")
        if executable is None:
            executable = args[0]

        opened = []
        try:
            streams, parents = self._get_handles(stdin, stdout, stderr, opened)
            self._child = _spawn(
                args, executable, cwd, env, streams, close_fds,
                tuple(pass_fds), restore_signals, start_new_session,
                None if process_group is None or process_group < 0 else process_group,
                None if umask < 0 else umask, preexec_fn)
        except BaseException:
            for fd in opened:
                os.close(fd)
            raise
        self.pid = _process_id(self._child)
        for fd in opened:
            if fd not in parents:
                os.close(fd)

        if parents[0] != -1 or parents[1] != -1 or parents[2] != -1:
            import io
        if parents[0] != -1:
            self.stdin = io.open(parents[0], "wb", bufsize)
            if self.text_mode:
                self.stdin = io.TextIOWrapper(
                    self.stdin, write_through=True,
                    line_buffering=line_buffering, encoding=encoding,
                    errors=errors)
        if parents[1] != -1:
            self.stdout = io.open(parents[1], "rb", bufsize)
            if self.text_mode:
                self.stdout = io.TextIOWrapper(
                    self.stdout, encoding=encoding, errors=errors)
        if parents[2] != -1:
            self.stderr = io.open(parents[2], "rb", bufsize)
            if self.text_mode:
                self.stderr = io.TextIOWrapper(
                    self.stderr, encoding=encoding, errors=errors)

    def _get_handles(self, stdin, stdout, stderr, opened):
        """Return the descriptors for the child and for this process, with -1
        for a stream that is inherited or not a pipe. New descriptors go to
        `opened`."""
        streams = [-1, -1, -1]
        parents = [-1, -1, -1]
        index = 0
        for given in (stdin, stdout, stderr):
            if given is None:
                pass
            elif isinstance(given, int):
                if given == PIPE:
                    reader, writer = os.pipe()
                    opened.append(reader)
                    opened.append(writer)
                    if index == 0:
                        streams[index], parents[index] = reader, writer
                    else:
                        streams[index], parents[index] = writer, reader
                elif given == DEVNULL:
                    fd = os.open(os.devnull, os.O_RDWR)
                    opened.append(fd)
                    streams[index] = fd
                elif given == STDOUT and index == 2:
                    # child's stdout is not set, use parent's stdout
                    streams[index] = streams[1] if streams[1] != -1 else 1
                elif given == STDOUT:
                    raise ValueError("STDOUT can only be used for stderr")
                else:
                    streams[index] = given
            else:
                # Assuming file-like object
                streams[index] = given.fileno()
            index += 1
        return streams, parents

    @property
    def universal_newlines(self):
        # universal_newlines as retained as an alias of text_mode for API
        # compatibility.
        return self.text_mode

    def __repr__(self):
        return "<%s: returncode: %s args: %s>" % (
            type(self).__name__, self.returncode,
            (repr(self.args) if len(repr(self.args)) <= 80
             else repr(self.args)[:76] + "..."))

    def __enter__(self):
        return self

    def __exit__(self, exc_type, value, traceback):
        if self.stdout:
            self.stdout.close()
        if self.stderr:
            self.stderr.close()
        try:  # Flushing a BufferedWriter may raise an error
            if self.stdin:
                self.stdin.close()
        finally:
            if exc_type is KeyboardInterrupt:
                # The child most likely got the same SIGINT. Give it a moment
                # to end by itself.
                if self._sigint_wait_secs > 0:
                    try:
                        self._wait(self._sigint_wait_secs)
                    except TimeoutExpired:
                        pass
                self._sigint_wait_secs = 0
            else:
                # Wait for the process to terminate, to avoid zombies.
                self.wait()

    def poll(self):
        """Check if child process has terminated. Set and return returncode
        attribute."""
        if self.returncode is None:
            status = _wait(self._child, 0)
            if status is not None:
                self.returncode = os.waitstatus_to_exitcode(status)
        return self.returncode

    def _wait(self, timeout):
        if self.returncode is None:
            status = _wait(self._child, timeout)
            if status is None:
                raise TimeoutExpired(self.args, timeout)
            self.returncode = os.waitstatus_to_exitcode(status)
        return self.returncode

    def wait(self, timeout=None):
        """Wait for child process to terminate; returns self.returncode."""
        try:
            return self._wait(timeout)
        except KeyboardInterrupt:
            self._after_interrupt(timeout)
            raise

    def _after_interrupt(self, timeout):
        # https://bugs.python.org/issue25942
        # The first keyboard interrupt waits briefly for the child to exit
        # under the common assumption that it also received the ^C
        # generated SIGINT and will exit rapidly.
        wait = self._sigint_wait_secs
        self._sigint_wait_secs = 0  # nothing else should wait.
        if timeout is not None:
            wait = min(wait, timeout)
        try:
            self._wait(wait)
        except TimeoutExpired:
            pass

    def _stdin_write(self, input):
        if input:
            try:
                self.stdin.write(input)
            except BrokenPipeError:
                pass  # communicate() must ignore broken pipe errors.
        self._close_stdin()

    def _close_stdin(self):
        try:
            self.stdin.close()
        except BrokenPipeError:
            pass  # communicate() must ignore broken pipe errors.

    def communicate(self, input=None, timeout=None):
        """Interact with process: Send data to stdin and close it.
        Read data from stdout and stderr, until end-of-file is
        reached.  Wait for process to terminate.

        The optional "input" argument should be data to be sent to the
        child process, or None, if no data should be sent to the child.
        communicate() returns a tuple (stdout, stderr).

        By default, all communication is in bytes, and therefore any
        "input" should be bytes, and the (stdout, stderr) will be bytes.
        If in text mode (indicated by self.text_mode), any "input" should
        be a string, and (stdout, stderr) will be strings decoded
        according to locale encoding, or by "encoding" if set. Text mode
        is triggered by setting any of text, encoding, errors or
        universal_newlines.
        """
        if self._transfer is not None and input:
            raise ValueError("Cannot send input after starting communication")

        pipes = [pipe for pipe in (self.stdin, self.stdout, self.stderr)
                 if pipe is not None]
        # With one pipe, reading it to the end is enough.
        if timeout is None and self._transfer is None and len(pipes) <= 1:
            stdout = None
            stderr = None
            if self.stdin:
                self._stdin_write(input)
            elif self.stdout:
                stdout = self.stdout.read()
                self.stdout.close()
            elif self.stderr:
                stderr = self.stderr.read()
                self.stderr.close()
            self.wait()
            return stdout, stderr

        end = None if timeout is None else time.monotonic() + timeout
        try:
            stdout, stderr = self._communicate(input, end, timeout)
            self._wait_until(end, timeout)
        except KeyboardInterrupt:
            self._after_interrupt(None if end is None else self._left(end))
            raise
        return stdout, stderr

    def _left(self, end):
        return max(0, end - time.monotonic())

    def _wait_until(self, end, timeout):
        if end is None:
            self._wait(None)
            return
        if self.returncode is None:
            status = _wait(self._child, self._left(end))
            if status is None:
                raise TimeoutExpired(self.args, timeout)
            self.returncode = os.waitstatus_to_exitcode(status)

    def _communicate(self, input, end, timeout):
        if self._transfer is None:
            stdin = None
            if self.stdin:
                # Flush stdio buffer.  This might block, if the user has
                # been writing to .stdin in an uncontrolled fashion.
                try:
                    self.stdin.flush()
                except BrokenPipeError:
                    pass  # communicate() must ignore BrokenPipeError.
                if not input:
                    self._close_stdin()
                else:
                    stdin = self.stdin.fileno()
                    if self.text_mode:
                        input = _encode(input, self._encoding, self._errors)
            self._transfer = _transfer(
                stdin, input if stdin is not None else None,
                [pipe.fileno() for pipe in (self.stdout, self.stderr)
                 if pipe and not pipe.closed])

        while True:
            state = _advance(self._transfer,
                             None if end is None else self._left(end))
            if state == "finished":
                break
            if state == "input":
                self._close_stdin()
                continue
            # The output so far is bytes, in text mode too.
            stdout, stderr = self._collect()
            raise TimeoutExpired(self.args, timeout, output=stdout or None,
                                 stderr=stderr or None)

        stdout, stderr = self._collect()
        if self.text_mode:
            if stdout is not None:
                stdout = _decode(stdout, self._encoding, self._errors)
            if stderr is not None:
                stderr = _decode(stderr, self._encoding, self._errors)
        if self.stdout:
            self.stdout.close()
        if self.stderr:
            self.stderr.close()
        return stdout, stderr

    def _collect(self):
        data = _outputs(self._transfer)
        stdout = data.pop(0) if self.stdout else None
        stderr = data.pop(0) if self.stderr else None
        return stdout, stderr

    def send_signal(self, sig):
        """Send a signal to the process."""
        # Skip signalling a process that we know has already died.
        self.poll()
        if self.returncode is not None:
            return
        # The race condition can still happen if the process exits between
        # poll() and kill(), but its ID stays taken until somebody waits.
        try:
            os.kill(self.pid, sig)
        except ProcessLookupError:
            pass

    def terminate(self):
        """Terminate the process with SIGTERM"""
        import signal
        self.send_signal(signal.SIGTERM)

    def kill(self):
        """Kill the process with SIGKILL"""
        import signal
        self.send_signal(signal.SIGKILL)
