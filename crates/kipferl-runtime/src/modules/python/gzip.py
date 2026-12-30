"""Read and write gzip files.

See https://docs.python.org/3.12/library/gzip.html

Adapted for Kipferl from Lib/gzip.py of CPython 3.12. Copyright (c) 2001-2023
Python Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""

import _deflate
import builtins
import errno
import io
import os
import struct
import time
from binascii import crc32

__all__ = ["BadGzipFile", "GzipFile", "open", "compress", "decompress"]

FTEXT, FHCRC, FEXTRA, FNAME, FCOMMENT = 1, 2, 4, 8, 16

READ, WRITE = 1, 2

_COMPRESS_LEVEL_FAST = 1
_COMPRESS_LEVEL_TRADEOFF = 6
_COMPRESS_LEVEL_BEST = 9

READ_BUFFER_SIZE = 128 * 1024

# decompress() keeps the whole result in memory.
_MAX_DATA_SIZE = 64 * 1024 * 1024

_ENDED_EARLY = "Compressed file ended before the end-of-stream marker was reached"


def open(filename, mode="rb", compresslevel=_COMPRESS_LEVEL_BEST,
         encoding=None, errors=None, newline=None):
    """Open a gzip-compressed file in binary or text mode."""
    if "t" in mode:
        if "b" in mode:
            raise ValueError("Invalid mode: %r" % (mode,))
    else:
        if encoding is not None:
            raise ValueError("Argument 'encoding' not supported in binary mode")
        if errors is not None:
            raise ValueError("Argument 'errors' not supported in binary mode")
        if newline is not None:
            raise ValueError("Argument 'newline' not supported in binary mode")

    gz_mode = mode.replace("t", "")
    if isinstance(filename, (str, bytes)) or hasattr(filename, '__fspath__'):
        binary_file = GzipFile(filename, gz_mode, compresslevel)
    elif hasattr(filename, "read") or hasattr(filename, "write"):
        binary_file = GzipFile(None, gz_mode, compresslevel, filename)
    else:
        raise TypeError("filename must be a str or bytes object, or a file")

    if "t" in mode:
        return io.TextIOWrapper(binary_file, encoding, errors, newline)
    return binary_file


class BadGzipFile(OSError):
    """Exception raised in some cases for invalid gzip files."""


def _header(compresslevel, mtime, name=b"", system=255):
    if mtime is None:
        mtime = time.time()
    if compresslevel == _COMPRESS_LEVEL_BEST:
        xfl = 2
    elif compresslevel == _COMPRESS_LEVEL_FAST:
        xfl = 4
    else:
        xfl = 0
    header = struct.pack("<BBBBLBB", 0x1f, 0x8b, 8, FNAME if name else 0, int(mtime), xfl, system)
    return header + name + b"\0" if name else header


class GzipFile(_deflate.Reader):
    """A gzip file that works like a file object in binary mode."""

    myfileobj = None
    fileobj = None

    def __init__(self, filename=None, mode=None,
                 compresslevel=_COMPRESS_LEVEL_BEST, fileobj=None, mtime=None):
        if mode and ('t' in mode or 'U' in mode):
            raise ValueError("Invalid mode: {!r}".format(mode))
        if mode and 'b' not in mode:
            mode += 'b'
        self._start()
        if fileobj is None:
            fileobj = self.myfileobj = builtins.open(filename, mode or 'rb')
        try:
            if filename is None:
                filename = getattr(fileobj, 'name', '')
                if not isinstance(filename, (str, bytes)):
                    filename = ''
            else:
                filename = os.fspath(filename)
            self.name = filename
            origmode = mode
            if mode is None:
                mode = getattr(fileobj, 'mode', 'rb')
            if mode.startswith('r'):
                self.mode = READ
                self._first_byte = None
                self._restart()
            elif mode.startswith(('w', 'a', 'x')):
                if origmode is None:
                    import warnings
                    warnings.warn(
                        "GzipFile was opened for writing, but this will "
                        "change in future Python releases.  "
                        "Specify the mode argument for opening it for writing.",
                        FutureWarning, 2)
                self.mode = WRITE
                self.crc = 0
                self.size = 0
                self.compress = _deflate.compressor(compresslevel)
                fileobj.write(_header(compresslevel, mtime, self._stored_name()))
            else:
                raise ValueError("Invalid mode: {!r}".format(mode))
            self.fileobj = fileobj
        except:
            self._close()
            raise

    def _stored_name(self):
        name = os.path.basename(self.name)
        if isinstance(name, str):
            # The format wants Latin-1. Leave out other names.
            try:
                name = name.encode('latin-1')
            except UnicodeEncodeError:
                return b''
        return name[:-3] if name[-3:] == b'.gz' else name

    def _restart(self):
        self._pending = b''
        self._new_member = True
        self._decompressor = None
        self.mtime = None

    def _check(self):
        if self.fileobj is None:
            raise ValueError('I/O operation on closed file')
        if self.mode != READ:
            raise OSError(errno.EBADF, "read() on write-only GzipFile object")

    def __repr__(self):
        return '<gzip ' + repr(self.fileobj)[1:-1] + ' ' + hex(id(self)) + '>'

    def _raw_read(self, size):
        data = self._pending[:size]
        self._pending = self._pending[size:]
        while len(data) < size:
            more = self.fileobj.read(size - len(data))
            if not more:
                break
            data += more
        return data

    def _read_exact(self, size):
        data = self._raw_read(size)
        if len(data) < size:
            raise EOFError(_ENDED_EARLY)
        return data

    def _read_header(self):
        magic = self._raw_read(2)
        if magic == b'':
            return False
        if magic != b'\037\213':
            raise BadGzipFile('Not a gzipped file (%r)' % magic)
        method, flag, mtime = struct.unpack("<BBIxx", self._read_exact(8))
        if method != 8:
            raise BadGzipFile('Unknown compression method')
        if flag & FEXTRA:
            length, = struct.unpack("<H", self._read_exact(2))
            self._read_exact(length)
        for text in (FNAME, FCOMMENT):
            if flag & text:
                while self._raw_read(1) not in (b'', b'\000'):
                    pass
        if flag & FHCRC:
            self._read_exact(2)
        self.mtime = mtime
        return True

    def _read_trailer(self):
        self._pending = self._decompressor.unused_data + self._pending
        crc, size = struct.unpack("<II", self._read_exact(8))
        if crc != self._member_crc:
            raise BadGzipFile("CRC check failed %s != %s" % (hex(crc), hex(self._member_crc)))
        if size != self._member_size & 0xffffffff:
            raise BadGzipFile("Incorrect length of data produced")
        # Zero bytes can fill the space after a member.
        byte = b'\0'
        while byte == b'\0':
            byte = self._raw_read(1)
        self._pending = byte + self._pending

    def _next(self, size):
        while True:
            if self._new_member:
                if not self._read_header():
                    return b''
                self._new_member = False
                self._decompressor = _deflate.decompressor()
                self._member_crc = 0
                self._member_size = 0
            elif self._decompressor.eof:
                # As in CPython, a damaged end is an error after the data.
                self._read_trailer()
                self._new_member = True
                continue
            # The decompressor can hold output from the input before.
            data = self._decompressor.decompress(b'', size)
            if not data and not self._decompressor.eof:
                raw = self._pending or self.fileobj.read(READ_BUFFER_SIZE)
                self._pending = b''
                if not raw:
                    raise EOFError(_ENDED_EARLY)
                data = self._decompressor.decompress(raw, size)
            self._member_crc = crc32(data, self._member_crc)
            self._member_size += len(data)
            if data:
                return data

    def write(self, data):
        if self.fileobj is None:
            raise ValueError('I/O operation on closed file')
        if self.mode != WRITE:
            raise OSError(errno.EBADF, "write() on read-only GzipFile object")
        data = _deflate.as_bytes(data)
        if data:
            compressed = self.compress.compress(data)
            if compressed:
                self.fileobj.write(compressed)
            self.crc = crc32(data, self.crc)
            self.size += len(data)
        return len(data)

    def close(self):
        fileobj = self.fileobj
        if fileobj is None:
            return
        try:
            if self.mode == WRITE:
                fileobj.write(self.compress.flush())
                fileobj.write(struct.pack("<LL", self.crc, self.size & 0xffffffff))
        finally:
            self._close()

    def _close(self):
        self.fileobj = None
        myfileobj = self.myfileobj
        if myfileobj is not None:
            self.myfileobj = None
            myfileobj.close()

    @property
    def closed(self):
        return self.fileobj is None

    def flush(self):
        if self.fileobj is None:
            raise ValueError('I/O operation on closed file')
        if self.mode == WRITE:
            self.fileobj.write(self.compress.flush(False))
            self.fileobj.flush()

    def fileno(self):
        return self.fileobj.fileno()

    def rewind(self):
        if self.mode != READ:
            raise OSError("Can't rewind in write mode")
        self.seek(0)

    def _rewind(self):
        self.fileobj.seek(0)
        self._restart()

    def readable(self):
        return self.mode == READ

    def writable(self):
        return self.mode == WRITE

    def seekable(self):
        return True

    def tell(self):
        if self.fileobj is None:
            raise ValueError('I/O operation on closed file')
        return self.size if self.mode == WRITE else self._position

    def seek(self, offset, whence=0):
        if self.fileobj is None:
            raise ValueError('I/O operation on closed file')
        if whence == 1:
            offset += self.tell()
        elif self.mode == READ and whence == 2:
            while self.read(1 << 20):
                pass
            offset += self._position
        elif whence != 0:
            if self.mode == WRITE:
                raise ValueError('Seek from end not supported')
            raise ValueError(f"Invalid value for whence: {whence}")
        if self.mode == READ:
            return self._seek_to(offset)
        if offset < self.size:
            raise OSError('Negative seek in write mode')
        while self.size < offset:
            self.write(bytes(min(offset - self.size, 32768)))
        return self.size


def compress(data, compresslevel=_COMPRESS_LEVEL_BEST, *, mtime=None):
    """Compress data in one shot and return the compressed bytes."""
    data = _deflate.as_bytes(data)
    if not -1 <= compresslevel <= 9:
        raise _deflate.error("Bad compression level")
    if len(data) > _MAX_DATA_SIZE:
        raise ValueError("data too large")
    stream = _deflate.compressor(compresslevel)
    # zlib writes the header for mtime 0 and names the system.
    header = _header(compresslevel, mtime, system=3 if mtime == 0 else 255)
    return (header + stream.compress(data) + stream.flush()
            + struct.pack("<LL", crc32(data), len(data) & 0xffffffff))


def decompress(data):
    """Decompress gzip data in one shot and return the bytes."""
    with GzipFile(fileobj=io.BytesIO(_deflate.as_bytes(data)), mode="rb") as stream:
        try:
            result = stream.read(_MAX_DATA_SIZE + 1)
        except BadGzipFile as error:
            if error.args[0].startswith("CRC"):
                raise BadGzipFile("CRC check failed") from None
            raise
    if len(result) > _MAX_DATA_SIZE:
        raise ValueError("decompressed data too large")
    return result
