import _io
from _io import (BufferedRandom, BufferedReader, BufferedWriter, BytesIO,
                 DEFAULT_BUFFER_SIZE, FileIO, SEEK_CUR, SEEK_END, SEEK_SET,
                 StringIO, TextIOWrapper, UnsupportedOperation, open)

BlockingIOError = BlockingIOError
IOBase = _io._IOBase
RawIOBase = _io._RawIOBase
BufferedIOBase = _io._BufferedIOBase
TextIOBase = _io._TextIOBase


def open_code(path):
    return open(path, "rb")


def text_encoding(encoding, stacklevel=2):
    return "locale" if encoding is None else encoding


# The base classes for file objects that a program defines itself. They need
# nothing but read(), readinto() or write() from the subclass.

def _unsupported(self, name):
    raise UnsupportedOperation("%s.%s() not supported"
                               % (type(self).__name__, name))


def _check_open(self):
    if self.closed:
        raise ValueError("I/O operation on closed file.")


class _Base:
    def seek(self, position, whence=0):
        _unsupported(self, "seek")

    def tell(self):
        return self.seek(0, 1)

    def truncate(self, size=None):
        _unsupported(self, "truncate")

    def fileno(self):
        _unsupported(self, "fileno")

    def flush(self):
        _check_open(self)

    def close(self):
        if not self.closed:
            try:
                self.flush()
            finally:
                self._kipferl_closed = True

    @property
    def closed(self):
        return getattr(self, "_kipferl_closed", False)

    def isatty(self):
        _check_open(self)
        return False

    def readable(self):
        return False

    def writable(self):
        return False

    def seekable(self):
        return False

    def __enter__(self):
        _check_open(self)
        return self

    def __exit__(self, *exception):
        self.close()

    def __iter__(self):
        _check_open(self)
        return self

    def __next__(self):
        line = self.readline()
        if not line:
            raise StopIteration
        return line

    def readline(self, size=-1):
        if size is None:
            size = -1
        parts = []
        length = 0
        while size < 0 or length < size:
            byte = self.read(1)
            if not byte:
                break
            parts.append(byte)
            length += 1
            if byte == b"\n":
                break
        return b"".join(parts)

    def readlines(self, hint=None):
        if hint is None or hint <= 0:
            return list(self)
        lines = []
        total = 0
        for line in self:
            lines.append(line)
            total += len(line)
            if total > hint:
                break
        return lines

    def writelines(self, lines):
        _check_open(self)
        for line in lines:
            self.write(line)


class _RawBase:
    def read(self, size=-1):
        if size is None:
            size = -1
        if size < 0:
            return self.readall()
        buffer = bytearray(size)
        count = self.readinto(buffer)
        if count is None:
            return None
        return bytes([buffer[index] for index in range(count)])

    def readall(self):
        parts = []
        while True:
            data = self.read(DEFAULT_BUFFER_SIZE)
            if not data:
                break
            parts.append(data)
        return b"".join(parts)

    def readinto(self, buffer):
        _unsupported(self, "readinto")

    def write(self, data):
        _unsupported(self, "write")


class _BufferedBase:
    def read(self, size=-1):
        _unsupported(self, "read")

    def read1(self, size=-1):
        _unsupported(self, "read1")

    def readinto(self, buffer):
        data = self.read(len(buffer))
        index = 0
        for byte in data:
            buffer[index] = byte
            index += 1
        return index

    def write(self, data):
        _unsupported(self, "write")

    def detach(self):
        _unsupported(self, "detach")


class _TextBase:
    encoding = None
    errors = None
    newlines = None

    def read(self, size=-1):
        _unsupported(self, "read")

    def readline(self, size=-1):
        _unsupported(self, "readline")

    def write(self, text):
        _unsupported(self, "write")

    def detach(self):
        _unsupported(self, "detach")


def _install(source, target):
    for name, value in source.__dict__.items():
        if name not in ("__module__", "__dict__", "__name__", "__doc__"):
            setattr(target, name, value)


class _BytesState:
    def __getstate__(self):
        return self.getvalue(), self.tell(), dict(self.__dict__) or None

    def __setstate__(self, state):
        if not isinstance(state, tuple) or len(state) < 3:
            raise TypeError("_io.BytesIO.__setstate__ argument should be 3-tuple, got %s"
                            % type(state).__name__)
        self.__init__(state[0])
        self.seek(state[1])
        self.__dict__.update(state[2] or {})


class _StringState:
    def __getstate__(self):
        return self.getvalue(), self._newline(), self.tell(), dict(self.__dict__) or None

    def __setstate__(self, state):
        if not isinstance(state, tuple) or len(state) < 4:
            raise TypeError("_io.StringIO.__setstate__ argument should be 4-tuple, got %s"
                            % type(state).__name__)
        value, newline = state[:2]
        if newline in ("\r", "\r\n"):
            # The value has the line ends that __init__ writes.
            value = value.replace(newline, "\n")
        self.__init__(value, newline)
        self.seek(state[2])
        self.__dict__.update(state[3] or {})


_install(_BytesState, BytesIO)
_install(_StringState, StringIO)
_install(_Base, IOBase)
_install(_RawBase, RawIOBase)
_install(_BufferedBase, BufferedIOBase)
_install(_TextBase, TextIOBase)
