import io

CHUNK_SIZE = 65536


class error(Exception):
    pass


def as_bytes(data):
    if isinstance(data, bytes):
        return data
    if type(data).__name__ in ("bytearray", "array"):
        return bytes(data)
    raise TypeError(f"a bytes-like object is required, not '{type(data).__name__}'")


class Reader(io.BufferedIOBase):
    """A buffered stream over _next(size), which returns b"" at its end.

    _rewind() has to start again, for a step back."""

    def _start(self):
        self._chunk = io.BytesIO()
        self._position = 0

    def _fill(self, size=CHUNK_SIZE):
        data = self._next(size)
        self._chunk = io.BytesIO(data)
        return len(data) > 0

    def _check(self):
        if self.closed:
            raise ValueError("I/O operation on closed file.")

    def readable(self):
        self._check()
        return True

    def read(self, size=-1):
        self._check()
        if size is None or size < 0:
            data = self._chunk.read()
            if not self._fill():
                self._position += len(data)
                return data
            output = io.BytesIO()
            output.write(data)
            while True:
                output.write(self._chunk.read())
                if not self._fill():
                    break
            data = output.getvalue()
        else:
            data = self._chunk.read(size)
            while len(data) < size and self._fill(max(size - len(data), CHUNK_SIZE)):
                data += self._chunk.read(size - len(data))
        self._position += len(data)
        return data

    def read1(self, size=-1):
        self._check()
        if size is None or size < 0:
            size = CHUNK_SIZE
        data = self._chunk.read(size)
        if not data and size and self._fill():
            data = self._chunk.read(size)
        self._position += len(data)
        return data

    def readinto(self, buffer):
        data = self.read(len(buffer))
        for index, byte in enumerate(data):
            buffer[index] = byte
        return len(data)

    def peek(self, size=1):
        self._check()
        place = self._chunk.tell()
        data = self._chunk.read()
        self._chunk.seek(place)
        if not data and self._fill():
            data = self._chunk.read()
            self._chunk.seek(0)
        return data

    def readline(self, size=-1):
        self._check()
        if size is None:
            size = -1
        line = self._chunk.readline(size)
        while line[-1:] != b"\n" and len(line) != size and self._fill():
            line += self._chunk.readline(size - len(line) if size >= 0 else -1)
        self._position += len(line)
        return line

    def __iter__(self):
        self._check()
        return self

    def __next__(self):
        line = self.readline()
        if not line:
            raise StopIteration
        return line

    def tell(self):
        self._check()
        return self._position

    def _seek_to(self, target):
        if target < self._position:
            self._rewind()
            self._start()
        while self._position < target:
            if not self.read(min(target - self._position, 1 << 20)):
                break
        return self._position
