"""Read and write ZIP files.

See https://docs.python.org/3.12/library/zipfile.html

Adapted for Kipferl from Lib/zipfile/__init__.py of CPython 3.12. Copyright (c)
2001-2023 Python Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
Entries are stored or deflated. Encryption, bzip2, LZMA, Path and PyZipFile are
missing.
"""

import _deflate
import io
import os
import shutil
import stat
import struct
import time
from binascii import crc32

__all__ = ["BadZipFile", "BadZipfile", "error",
           "ZIP_STORED", "ZIP_DEFLATED", "ZIP_BZIP2", "ZIP_LZMA",
           "is_zipfile", "ZipInfo", "ZipFile", "LargeZipFile"]


class BadZipFile(Exception):
    pass


class LargeZipFile(Exception):
    """Raised when a file needs ZIP64 extensions and they are disabled."""


error = BadZipfile = BadZipFile

ZIP64_LIMIT = (1 << 31) - 1
ZIP_FILECOUNT_LIMIT = (1 << 16) - 1
ZIP_MAX_COMMENT = (1 << 16) - 1

ZIP_STORED = 0
ZIP_DEFLATED = 8
ZIP_BZIP2 = 12
ZIP_LZMA = 14

DEFAULT_VERSION = 20
ZIP64_VERSION = 45
MAX_EXTRACT_VERSION = 63

_END = "<4s4H2LH"
_END_SIZE = 22
_END64_LOCATOR = "<4sLQL"
_END64_LOCATOR_SIZE = 20
_END64 = "<4sQ2H2L4Q"
_END64_SIZE = 56
_CENTRAL = "<4s4B4HL2L5H2L"
_CENTRAL_SIZE = 46
_LOCAL = "<4s2B4HL2L2H"
_LOCAL_SIZE = 30

_ENCRYPTED = 1 << 0
_DATA_DESCRIPTOR = 1 << 3
_COMPRESSED_PATCH = 1 << 5
_STRONG_ENCRYPTION = 1 << 6
_UTF_FILENAME = 1 << 11

_CP437 = ("ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐"
          "└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\xa0")

_compressor_names = {ZIP_STORED: 'store', ZIP_DEFLATED: 'deflate', ZIP_BZIP2: 'bzip2', ZIP_LZMA: 'lzma'}


def _decode_name(name, flags, encoding):
    if flags & _UTF_FILENAME:
        return name.decode('utf-8')
    if encoding:
        return name.decode(encoding)
    return ''.join([chr(byte) if byte < 128 else _CP437[byte - 128] for byte in name])


def is_zipfile(filename):
    """Tell whether a file or a file object is a ZIP file."""
    try:
        if hasattr(filename, "read"):
            return _read_end(filename) is not None
        with open(filename, "rb") as stream:
            return _read_end(stream) is not None
    except (OSError, BadZipFile):
        return False


def _read_end(stream):
    """Return the count, size, offset, comment and place of the directory."""
    stream.seek(0, 2)
    file_size = stream.tell()
    if file_size < _END_SIZE:
        return None
    place = file_size - _END_SIZE
    stream.seek(place)
    data = stream.read(_END_SIZE)
    comment = b""
    if data[:4] != b"PK\005\006" or data[-2:] != b"\000\000":
        # A comment follows the record. Search for its start from the end.
        start = max(file_size - ZIP_MAX_COMMENT - _END_SIZE, 0)
        stream.seek(start)
        tail = stream.read(ZIP_MAX_COMMENT + _END_SIZE)
        # Latin-1 keeps every byte, so text finds the signature.
        index = tail.decode("latin-1").rfind("PK\005\006")
        if index < 0 or len(tail) - index < _END_SIZE:
            return None
        data = tail[index:index + _END_SIZE]
        size = struct.unpack("<H", data[20:])[0]
        comment = tail[index + _END_SIZE:index + _END_SIZE + size]
        place = start + index
    fields = struct.unpack(_END, data)
    return _read_end64(stream, place, [fields[4], fields[5], fields[6], comment, place])


def _read_end64(stream, place, end):
    offset = place - _END64_LOCATOR_SIZE
    if offset < 0:
        return end
    stream.seek(offset)
    signature, disk, start, disks = struct.unpack(_END64_LOCATOR, stream.read(_END64_LOCATOR_SIZE))
    if signature != b"PK\006\007":
        return end
    if disk != 0 or disks > 1:
        raise BadZipFile("zipfiles that span multiple disks are not supported")
    offset -= _END64_SIZE
    if start > offset:
        raise BadZipFile("Corrupt zip64 end of central directory locator")
    stream.seek(start)
    extra = offset - start
    data = stream.read(_END64_SIZE)
    if data[:4] != b"PK\006\006" and extra:
        stream.seek(offset)
        extra = 0
        data = stream.read(_END64_SIZE)
    if data[:4] != b"PK\006\006":
        raise BadZipFile("Zip64 end of central directory record not found")
    fields = struct.unpack(_END64, data)
    if fields[8] + fields[9] != start or fields[1] + 12 != _END64_SIZE + extra:
        raise BadZipFile("Corrupt zip64 end of central directory record")
    return [fields[7], fields[8], fields[9], end[3], offset - extra]


def _clean_name(filename):
    end = filename.find("\0")
    return filename if end < 0 else filename[:end]


def _dos_time(date_time):
    date = (date_time[0] - 1980) << 9 | date_time[1] << 5 | date_time[2]
    return date_time[3] << 11 | date_time[4] << 5 | date_time[5] // 2, date


def _without_zip64(extra):
    result = b""
    while len(extra) >= 4:
        kind, size = struct.unpack("<HH", extra[:4])
        if kind != 1:
            result += extra[:size + 4]
        extra = extra[size + 4:]
    return result + extra


class ZipInfo:
    """The attributes of one entry of an archive."""

    __slots__ = (
        'orig_filename', 'filename', 'date_time', 'compress_type', '_compresslevel',
        'comment', 'extra', 'create_system', 'create_version', 'extract_version',
        'reserved', 'flag_bits', 'volume', 'internal_attr', 'external_attr',
        'header_offset', 'CRC', 'compress_size', 'file_size', '_raw_time', '_end_offset',
    )

    def __init__(self, filename="NoName", date_time=(1980, 1, 1, 0, 0, 0)):
        self.orig_filename = filename
        self.filename = _clean_name(filename)
        self.date_time = date_time
        if date_time[0] < 1980:
            raise ValueError('ZIP does not support timestamps before 1980')
        self.compress_type = ZIP_STORED
        self._compresslevel = None
        self.comment = b""
        self.extra = b""
        self.create_system = 3
        self.create_version = DEFAULT_VERSION
        self.extract_version = DEFAULT_VERSION
        self.reserved = 0
        self.flag_bits = 0
        self.volume = 0
        self.internal_attr = 0
        self.external_attr = 0
        self.compress_size = 0
        self.file_size = 0
        self._end_offset = None

    def __repr__(self):
        result = ['<%s filename=%r' % (type(self).__name__, self.filename)]
        if self.compress_type != ZIP_STORED:
            result.append(' compress_type=%s' % _compressor_names.get(self.compress_type, self.compress_type))
        high = self.external_attr >> 16
        low = self.external_attr & 0xFFFF
        if high:
            result.append(' filemode=%r' % stat.filemode(high))
        if low:
            result.append(' external_attr=0x%x' % low)
        is_dir = self.is_dir()
        if not is_dir or self.file_size:
            result.append(' file_size=%r' % self.file_size)
        if ((not is_dir or self.compress_size)
                and (self.compress_type != ZIP_STORED or self.file_size != self.compress_size)):
            result.append(' compress_size=%r' % self.compress_size)
        result.append('>')
        return ''.join(result)

    def FileHeader(self, zip64=None):
        """Return the header before the data of the entry."""
        time_field, date_field = _dos_time(self.date_time)
        if self.flag_bits & _DATA_DESCRIPTOR:
            crc = compress_size = file_size = 0
        else:
            crc = self.CRC
            compress_size = self.compress_size
            file_size = self.file_size
        extra = self.extra
        if zip64 is None:
            zip64 = file_size > ZIP64_LIMIT or compress_size > ZIP64_LIMIT
        if zip64:
            extra += struct.pack("<HHQQ", 1, 16, file_size, compress_size)
            file_size = compress_size = 0xffffffff
            self.extract_version = max(ZIP64_VERSION, self.extract_version)
            self.create_version = max(ZIP64_VERSION, self.create_version)
        filename, flag_bits = self._encode_name()
        header = struct.pack(_LOCAL, b"PK\003\004", self.extract_version, self.reserved, flag_bits,
                             self.compress_type, time_field, date_field, crc,
                             compress_size, file_size, len(filename), len(extra))
        return header + filename + extra

    def _encode_name(self):
        if self.filename.isascii():
            return self.filename.encode('ascii'), self.flag_bits
        return self.filename.encode('utf-8'), self.flag_bits | _UTF_FILENAME

    def _decode_extra(self, filename_crc):
        extra = self.extra
        while len(extra) >= 4:
            kind, size = struct.unpack('<HH', extra[:4])
            if size + 4 > len(extra):
                raise BadZipFile("Corrupt extra field %04x (size=%d)" % (kind, size))
            data = extra[4:size + 4]
            if kind == 1:
                for name, field in (("file_size", "File size"), ("compress_size", "Compress size"),
                                    ("header_offset", "Header offset")):
                    if getattr(self, name) == 0xffffffff:
                        if len(data) < 8:
                            raise BadZipFile(f"Corrupt zip64 extra field. {field} not found.")
                        setattr(self, name, struct.unpack('<Q', data[:8])[0])
                        data = data[8:]
            elif kind == 0x7075:
                if len(data) < 5:
                    raise BadZipFile('Corrupt unicode path extra field (0x7075)')
                version, name_crc = struct.unpack('<BL', data[:5])
                if version == 1 and name_crc == filename_crc:
                    try:
                        name = data[5:].decode('utf-8')
                    except UnicodeDecodeError as e:
                        raise BadZipFile('Corrupt unicode path extra field (0x7075): invalid utf-8 bytes') from e
                    if name:
                        self.filename = _clean_name(name)
                    else:
                        import warnings
                        warnings.warn("Empty unicode path extra field (0x7075)", stacklevel=2)
            extra = extra[size + 4:]

    @classmethod
    def from_file(cls, filename, arcname=None, *, strict_timestamps=True):
        """Describe a file or directory of the file system."""
        filename = os.fspath(filename)
        info = os.stat(filename)
        is_dir = stat.S_ISDIR(info.st_mode)
        date_time = tuple(time.localtime(info.st_mtime)[0:6])
        if not strict_timestamps and date_time[0] < 1980:
            date_time = (1980, 1, 1, 0, 0, 0)
        elif not strict_timestamps and date_time[0] > 2107:
            date_time = (2107, 12, 31, 23, 59, 59)
        if arcname is None:
            arcname = filename
        arcname = os.path.normpath(arcname)
        while arcname[0] == "/":
            arcname = arcname[1:]
        if is_dir:
            arcname += '/'
        zinfo = cls(arcname, date_time)
        zinfo.external_attr = (info.st_mode & 0xFFFF) << 16
        if is_dir:
            zinfo.file_size = 0
            zinfo.external_attr |= 0x10
        else:
            zinfo.file_size = info.st_size
        return zinfo

    def is_dir(self):
        return self.filename.endswith('/')


def _check_compression(compression):
    if compression == ZIP_BZIP2:
        raise RuntimeError("Compression requires the (missing) bz2 module")
    if compression == ZIP_LZMA:
        raise RuntimeError("Compression requires the (missing) lzma module")
    if compression != ZIP_STORED and compression != ZIP_DEFLATED:
        raise NotImplementedError("That compression method is not supported")


class ZipExtFile(_deflate.Reader):
    """A file object for reading one entry. ZipFile.open() returns it."""

    def __init__(self, archive, zinfo, start):
        _check_compression(zinfo.compress_type)
        self._archive = archive
        self._zinfo = zinfo
        self._file = archive.fp
        self._data_start = start
        self.name = zinfo.filename
        self.mode = 'r'
        self.newlines = None
        self._start()
        self._rewind()

    def _rewind(self):
        self._place = self._data_start
        self._compress_left = self._zinfo.compress_size
        self._left = self._zinfo.file_size
        self._crc = 0
        self._finished = False
        self._decompressor = _deflate.decompressor() if self._zinfo.compress_type == ZIP_DEFLATED else None

    def __repr__(self):
        if self.closed:
            return '<zipfile.ZipExtFile [closed]>'
        result = '<zipfile.ZipExtFile name=%r mode=%r' % (self.name, self.mode)
        if self._zinfo.compress_type != ZIP_STORED:
            result += ' compress_type=%s' % _compressor_names[self._zinfo.compress_type]
        return result + '>'

    def _read_raw(self, size):
        size = min(size, self._compress_left)
        if size <= 0:
            return b""
        if self._archive._writing:
            raise ValueError("Can't read from the ZIP file while there is an open writing handle on it. "
                             "Close the writing handle before trying to read.")
        # Every entry has its own place in the shared file.
        self._file.seek(self._place)
        data = self._file.read(size)
        if not data:
            raise EOFError
        self._place += len(data)
        self._compress_left -= len(data)
        return data

    def _next(self, size):
        if self._finished:
            return b""
        if self._decompressor is None:
            data = self._read_raw(size)
            self._finished = self._compress_left <= 0
        else:
            data = self._decompressor.decompress(b"", size)
            while not data and not self._decompressor.eof:
                raw = self._read_raw(size)
                if not raw:
                    break
                data = self._decompressor.decompress(raw, size)
            self._finished = self._decompressor.eof or not data
        data = data[:self._left]
        self._left -= len(data)
        if self._left <= 0:
            self._finished = True
        self._crc = crc32(data, self._crc)
        if self._finished and self._crc != self._zinfo.CRC:
            raise BadZipFile("Bad CRC-32 for file %r" % self.name)
        return data

    def seekable(self):
        self._check()
        return True

    def seek(self, offset, whence=0):
        if self.closed:
            raise ValueError("seek on closed file.")
        if whence == 1:
            offset += self._position
        elif whence == 2:
            offset += self._zinfo.file_size
        elif whence != 0:
            raise ValueError("whence must be os.SEEK_SET (0), os.SEEK_CUR (1), or os.SEEK_END (2)")
        return self._seek_to(min(max(offset, 0), self._zinfo.file_size))

    def close(self):
        if not self.closed:
            super().close()
            self._archive._release()


class _Counted:
    """Count the bytes for a stream without tell()."""

    def __init__(self, stream):
        self._stream = stream
        self._offset = 0

    def write(self, data):
        count = self._stream.write(data)
        self._offset += count
        return count

    def tell(self):
        return self._offset

    def flush(self):
        self._stream.flush()

    def close(self):
        self._stream.close()


class _ZipWriteFile(io.BufferedIOBase):
    def __init__(self, archive, zinfo, zip64):
        self._zinfo = zinfo
        self._zip64 = zip64
        self._archive = archive
        self._compressor = None
        if zinfo.compress_type == ZIP_DEFLATED:
            level = zinfo._compresslevel
            self._compressor = _deflate.compressor(-1 if level is None else level)
        self._file_size = 0
        self._compress_size = 0
        self._crc = 0

    def writable(self):
        return True

    def write(self, data):
        if self.closed:
            raise ValueError('I/O operation on closed file.')
        data = _deflate.as_bytes(data)
        self._file_size += len(data)
        self._crc = crc32(data, self._crc)
        self._write_data(data if self._compressor is None else self._compressor.compress(data))
        return len(data)

    def _write_data(self, data):
        if data:
            self._compress_size += len(data)
            self._archive.fp.write(data)

    def close(self):
        if self.closed:
            return
        archive = self._archive
        zinfo = self._zinfo
        try:
            super().close()
            if self._compressor is not None:
                self._write_data(self._compressor.flush())
            zinfo.compress_size = self._compress_size
            zinfo.CRC = self._crc
            zinfo.file_size = self._file_size
            if not self._zip64:
                if self._file_size > ZIP64_LIMIT:
                    raise RuntimeError("File size too large, try using force_zip64")
                if self._compress_size > ZIP64_LIMIT:
                    raise RuntimeError("Compressed size too large, try using force_zip64")
            stream = archive.fp
            if zinfo.flag_bits & _DATA_DESCRIPTOR:
                stream.write(struct.pack("<LLQQ" if self._zip64 else "<LLLL", 0x08074b50,
                                         zinfo.CRC, zinfo.compress_size, zinfo.file_size))
                archive.start_dir = stream.tell()
            else:
                archive.start_dir = stream.tell()
                stream.seek(zinfo.header_offset)
                stream.write(zinfo.FileHeader(self._zip64))
                stream.seek(archive.start_dir)
            archive.filelist.append(zinfo)
            archive.NameToInfo[zinfo.filename] = zinfo
        finally:
            archive._writing = False


class ZipFile:
    """Read, write and list the entries of a ZIP file."""

    fp = None
    _ignore_invalid_names = False

    def __init__(self, file, mode="r", compression=ZIP_STORED, allowZip64=True,
                 compresslevel=None, *, strict_timestamps=True, metadata_encoding=None):
        if mode not in ('r', 'w', 'x', 'a'):
            raise ValueError("ZipFile requires mode 'r', 'w', 'x', or 'a'")
        _check_compression(compression)
        self._allowZip64 = allowZip64
        self._didModify = False
        self.debug = 0
        self.NameToInfo = {}
        self.filelist = []
        self.compression = compression
        self.compresslevel = compresslevel
        self.mode = mode
        self.pwd = None
        self._comment = b''
        self._strict_timestamps = strict_timestamps
        self.metadata_encoding = metadata_encoding
        if metadata_encoding and mode != 'r':
            raise ValueError("metadata_encoding is only supported for reading files")
        if hasattr(file, '__fspath__'):
            file = os.fspath(file)
        self._filePassed = 0 if isinstance(file, str) else 1
        if self._filePassed:
            self.fp = file
            self.filename = getattr(file, 'name', None)
        else:
            self.filename = file
            self.fp = self._open_path(file, mode)
        self._users = 1
        self._seekable = True
        self._writing = False
        self.start_dir = 0
        try:
            if mode == 'r':
                self._read_directory()
            elif mode == 'a':
                try:
                    self._read_directory()
                    self.fp.seek(self.start_dir)
                except BadZipFile:
                    # Append an archive to a file of another kind.
                    self.fp.seek(0, 2)
                    self._didModify = True
                    self.start_dir = self.fp.tell()
            else:
                self._didModify = True
                try:
                    self.start_dir = self.fp.tell()
                except (AttributeError, OSError):
                    self.fp = _Counted(self.fp)
                    self._seekable = False
                else:
                    try:
                        self.fp.seek(self.start_dir)
                    except (AttributeError, OSError):
                        self._seekable = False
        except:
            self._release()
            self.fp = None
            raise

    @staticmethod
    def _open_path(path, mode):
        modes = {'r': ('rb',), 'w': ('w+b', 'wb'), 'x': ('x+b', 'xb'), 'a': ('r+b', 'w+b', 'wb')}[mode]
        for open_mode in modes[:-1]:
            try:
                return open(path, open_mode)
            except OSError:
                pass
        return open(path, modes[-1])

    def __enter__(self):
        return self

    def __exit__(self, type, value, traceback):
        self.close()

    def __repr__(self):
        result = ['<zipfile.%s' % type(self).__name__]
        if self.fp is None:
            result.append(' [closed]')
        else:
            if self._filePassed:
                result.append(' file=%r' % self.fp)
            elif self.filename is not None:
                result.append(' filename=%r' % self.filename)
            result.append(' mode=%r' % self.mode)
        result.append('>')
        return ''.join(result)

    def _read_directory(self):
        stream = self.fp
        try:
            end = _read_end(stream)
        except OSError:
            raise BadZipFile("File is not a zip file")
        if not end:
            raise BadZipFile("File is not a zip file")
        count, size, offset, self._comment, place = end
        # Other data can come before the archive.
        moved = place - size - offset
        self.start_dir = offset + moved
        if self.start_dir < 0:
            raise BadZipFile("Bad offset for central directory")
        stream.seek(self.start_dir)
        data = io.BytesIO(stream.read(size))
        total = 0
        while total < size:
            record = data.read(_CENTRAL_SIZE)
            if len(record) != _CENTRAL_SIZE:
                raise BadZipFile("Truncated central directory")
            record = struct.unpack(_CENTRAL, record)
            if record[0] != b"PK\001\002":
                raise BadZipFile("Bad magic number for central directory")
            name = data.read(record[12])
            zinfo = ZipInfo(_decode_name(name, record[5], self.metadata_encoding))
            zinfo.extra = data.read(record[13])
            zinfo.comment = data.read(record[14])
            (zinfo.create_version, zinfo.create_system, zinfo.extract_version, zinfo.reserved,
             zinfo.flag_bits, zinfo.compress_type, time_field, date_field,
             zinfo.CRC, zinfo.compress_size, zinfo.file_size) = record[1:12]
            if zinfo.extract_version > MAX_EXTRACT_VERSION:
                raise NotImplementedError("zip file version %.1f" % (zinfo.extract_version / 10))
            zinfo.volume, zinfo.internal_attr, zinfo.external_attr, zinfo.header_offset = record[15:19]
            zinfo.date_time = ((date_field >> 9) + 1980, date_field >> 5 & 0xF, date_field & 0x1F,
                               time_field >> 11, time_field >> 5 & 0x3F, (time_field & 0x1F) * 2)
            zinfo._decode_extra(crc32(name))
            zinfo.header_offset += moved
            self.filelist.append(zinfo)
            self.NameToInfo[zinfo.filename] = zinfo
            total += _CENTRAL_SIZE + record[12] + record[13] + record[14]
        end_offset = self.start_dir
        for zinfo in reversed(sorted(self.filelist, key=lambda zinfo: zinfo.header_offset)):
            zinfo._end_offset = end_offset
            end_offset = zinfo.header_offset

    def namelist(self):
        """Return the names of the entries."""
        return [zinfo.filename for zinfo in self.filelist]

    def infolist(self):
        """Return a ZipInfo for each entry."""
        return self.filelist

    def printdir(self, file=None):
        """Print a table of the entries."""
        print("%-46s %19s %12s" % ("File Name", "Modified    ", "Size"), file=file)
        for zinfo in self.filelist:
            date = "%d-%02d-%02d %02d:%02d:%02d" % tuple(zinfo.date_time[:6])
            print("%-46s %s %12d" % (zinfo.filename, date, zinfo.file_size), file=file)

    def testzip(self):
        """Read every entry and return the name of the first damaged one."""
        for zinfo in self.filelist:
            try:
                with self.open(zinfo.filename, "r") as stream:
                    while stream.read(1 << 20):
                        pass
            except BadZipFile:
                return zinfo.filename

    def getinfo(self, name):
        """Return the ZipInfo with this name."""
        info = self.NameToInfo.get(name)
        if info is None:
            raise KeyError('There is no item named %r in the archive' % name)
        return info

    def setpassword(self, pwd):
        """Set the default password for encrypted entries."""
        if pwd and not isinstance(pwd, bytes):
            raise TypeError("pwd: expected bytes, got %s" % type(pwd).__name__)
        self.pwd = pwd or None

    @property
    def comment(self):
        """The comment of the archive."""
        return self._comment

    @comment.setter
    def comment(self, comment):
        if not isinstance(comment, bytes):
            raise TypeError("comment: expected bytes, got %s" % type(comment).__name__)
        if len(comment) > ZIP_MAX_COMMENT:
            import warnings
            warnings.warn('Archive comment is too long; truncating to %d bytes'
                          % ZIP_MAX_COMMENT, stacklevel=2)
            comment = comment[:ZIP_MAX_COMMENT]
        self._comment = comment
        self._didModify = True

    def read(self, name, pwd=None):
        """Return the bytes of an entry."""
        with self.open(name, "r", pwd) as stream:
            return stream.read()

    def open(self, name, mode="r", pwd=None, *, force_zip64=False):
        """Return a file object for reading or writing an entry."""
        if mode not in ("r", "w"):
            raise ValueError('open() requires mode "r" or "w"')
        if pwd and mode == "w":
            raise ValueError("pwd is only supported for reading files")
        if not self.fp:
            raise ValueError("Attempt to use ZIP archive that was already closed")
        if isinstance(name, ZipInfo):
            zinfo = name
        elif mode == 'w':
            zinfo = ZipInfo(name)
            zinfo.compress_type = self.compression
            zinfo._compresslevel = self.compresslevel
        else:
            zinfo = self.getinfo(name)
        if mode == 'w':
            return self._open_to_write(zinfo, force_zip64)
        if self._writing:
            raise ValueError("Can't read from the ZIP file while there is an open writing handle on it. "
                             "Close the writing handle before trying to read.")
        self.fp.seek(zinfo.header_offset)
        header = self.fp.read(_LOCAL_SIZE)
        if len(header) != _LOCAL_SIZE:
            raise BadZipFile("Truncated file header")
        header = struct.unpack(_LOCAL, header)
        if header[0] != b"PK\003\004":
            raise BadZipFile("Bad magic number for file header")
        name_bytes = self.fp.read(header[10])
        if zinfo.flag_bits & _COMPRESSED_PATCH:
            raise NotImplementedError("compressed patched data (flag bit 5)")
        if zinfo.flag_bits & _STRONG_ENCRYPTION:
            raise NotImplementedError("strong encryption (flag bit 6)")
        if _decode_name(name_bytes, header[3], self.metadata_encoding) != zinfo.orig_filename:
            raise BadZipFile('File name in directory %r and header %r differ.'
                             % (zinfo.orig_filename, name_bytes))
        start = zinfo.header_offset + _LOCAL_SIZE + header[10] + header[11]
        if zinfo._end_offset is not None and start + zinfo.compress_size > zinfo._end_offset:
            message = f"Overlapped entries: {zinfo.orig_filename!r} (possible zip bomb)"
            if zinfo._end_offset != zinfo.header_offset:
                raise BadZipFile(message)
            import warnings
            warnings.warn(message, stacklevel=2)
        if zinfo.flag_bits & _ENCRYPTED:
            if not (pwd or self.pwd):
                raise RuntimeError("File %r is encrypted, password required for extraction" % name)
            raise NotImplementedError("Kipferl cannot decrypt ZIP entries")
        stream = ZipExtFile(self, zinfo, start)
        self._users += 1
        return stream

    def _open_to_write(self, zinfo, force_zip64=False):
        if force_zip64 and not self._allowZip64:
            raise ValueError("force_zip64 is True, but allowZip64 was False when opening the ZIP file.")
        if self._writing:
            raise ValueError("Can't write to the ZIP file while there is another write handle open on it. "
                             "Close the first handle before opening another.")
        zinfo.compress_size = 0
        zinfo.CRC = 0
        zinfo.flag_bits = 0
        if not self._seekable:
            zinfo.flag_bits |= _DATA_DESCRIPTOR
        if not zinfo.external_attr:
            zinfo.external_attr = 0o600 << 16
        # Compression can make data a little larger.
        zip64 = force_zip64 or zinfo.file_size * 1.05 > ZIP64_LIMIT
        if not self._allowZip64 and zip64:
            raise LargeZipFile("Filesize would require ZIP64 extensions")
        if self._seekable:
            self.fp.seek(self.start_dir)
        zinfo.header_offset = self.fp.tell()
        self._writecheck(zinfo)
        self._didModify = True
        stream = _ZipWriteFile(self, zinfo, zip64)
        self.fp.write(zinfo.FileHeader(zip64))
        self._writing = True
        return stream

    def extract(self, member, path=None, pwd=None):
        """Extract one entry and return the path of the new file."""
        return self._extract_member(member, os.getcwd() if path is None else os.fspath(path), pwd)

    def extractall(self, path=None, members=None, pwd=None):
        """Extract all entries, or the ones in members."""
        path = os.getcwd() if path is None else os.fspath(path)
        for member in self.namelist() if members is None else members:
            self._extract_member(member, path, pwd)

    def _extract_member(self, member, targetpath, pwd):
        if not isinstance(member, ZipInfo):
            member = self.getinfo(member)
        parts = member.filename.split("/")
        if self._ignore_invalid_names and (member.filename.startswith("/") or ".." in parts):
            return None
        # Nothing may leave the target directory.
        arcname = "/".join([part for part in parts if part not in ('', '.', '..')])
        if not arcname and not member.is_dir():
            if self._ignore_invalid_names:
                return None
            raise ValueError("Empty filename.")
        targetpath = os.path.normpath(os.path.join(targetpath, arcname))
        parent = os.path.dirname(targetpath)
        if parent and not os.path.exists(parent):
            os.makedirs(parent)
        if member.is_dir():
            if not os.path.isdir(targetpath):
                os.mkdir(targetpath)
            return targetpath
        with self.open(member, pwd=pwd) as source, open(targetpath, "wb") as target:
            shutil.copyfileobj(source, target)
        return targetpath

    def _writecheck(self, zinfo):
        if zinfo.filename in self.NameToInfo:
            import warnings
            warnings.warn('Duplicate name: %r' % zinfo.filename, stacklevel=3)
        if self.mode not in ('w', 'x', 'a'):
            raise ValueError("write() requires mode 'w', 'x', or 'a'")
        if not self.fp:
            raise ValueError("Attempt to write ZIP archive that was already closed")
        _check_compression(zinfo.compress_type)
        if not self._allowZip64:
            problem = None
            if len(self.filelist) >= ZIP_FILECOUNT_LIMIT:
                problem = "Files count"
            elif zinfo.file_size > ZIP64_LIMIT:
                problem = "Filesize"
            elif zinfo.header_offset > ZIP64_LIMIT:
                problem = "Zipfile size"
            if problem:
                raise LargeZipFile(problem + " would require ZIP64 extensions")

    def write(self, filename, arcname=None, compress_type=None, compresslevel=None):
        """Add a file or a directory of the file system."""
        if not self.fp:
            raise ValueError("Attempt to write to ZIP archive that was already closed")
        if self._writing:
            raise ValueError("Can't write to ZIP archive while an open writing handle exists")
        zinfo = ZipInfo.from_file(filename, arcname, strict_timestamps=self._strict_timestamps)
        if zinfo.is_dir():
            self.mkdir(zinfo)
            return
        zinfo.compress_type = self.compression if compress_type is None else compress_type
        zinfo._compresslevel = self.compresslevel if compresslevel is None else compresslevel
        with open(filename, "rb") as source, self.open(zinfo, 'w') as target:
            shutil.copyfileobj(source, target)

    def writestr(self, zinfo_or_arcname, data, compress_type=None, compresslevel=None):
        """Add an entry with this content, which is bytes or text."""
        if isinstance(data, str):
            data = data.encode("utf-8")
        if isinstance(zinfo_or_arcname, ZipInfo):
            zinfo = zinfo_or_arcname
        else:
            zinfo = ZipInfo(zinfo_or_arcname, tuple(time.localtime(time.time())[:6]))
            zinfo.compress_type = self.compression
            zinfo._compresslevel = self.compresslevel
            if zinfo.filename.endswith('/'):
                zinfo.external_attr = 0o40775 << 16 | 0x10
            else:
                zinfo.external_attr = 0o600 << 16
        if not self.fp:
            raise ValueError("Attempt to write to ZIP archive that was already closed")
        if self._writing:
            raise ValueError("Can't write to ZIP archive while an open writing handle exists.")
        if compress_type is not None:
            zinfo.compress_type = compress_type
        if compresslevel is not None:
            zinfo._compresslevel = compresslevel
        zinfo.file_size = len(data)
        with self.open(zinfo, mode='w') as target:
            target.write(data)

    def mkdir(self, zinfo_or_directory_name, mode=0o777):
        """Add a directory."""
        if isinstance(zinfo_or_directory_name, ZipInfo):
            zinfo = zinfo_or_directory_name
            if not zinfo.is_dir():
                raise ValueError("The given ZipInfo does not describe a directory")
        elif isinstance(zinfo_or_directory_name, str):
            name = zinfo_or_directory_name
            zinfo = ZipInfo(name if name.endswith("/") else name + "/")
            zinfo.external_attr = ((0o40000 | mode) & 0xFFFF) << 16 | 0x10
        else:
            raise TypeError("Expected type str or ZipInfo")
        zinfo.compress_size = 0
        zinfo.CRC = 0
        zinfo.file_size = 0
        if self._seekable and self.fp:
            self.fp.seek(self.start_dir)
        zinfo.header_offset = self.fp.tell() if self.fp else 0
        self._writecheck(zinfo)
        self._didModify = True
        self.filelist.append(zinfo)
        self.NameToInfo[zinfo.filename] = zinfo
        self.fp.write(zinfo.FileHeader(False))
        self.start_dir = self.fp.tell()

    def close(self):
        """Write the directory of a changed archive and close the file."""
        if self.fp is None:
            return
        if self._writing:
            raise ValueError("Can't close the ZIP file while there is an open writing handle on it. "
                             "Close the writing handle before closing the zip.")
        try:
            if self.mode != 'r' and self._didModify:
                if self._seekable:
                    self.fp.seek(self.start_dir)
                self._write_directory()
        finally:
            stream = self.fp
            self.fp = None
            self._release(stream)

    def _write_directory(self):
        for zinfo in self.filelist:
            time_field, date_field = _dos_time(zinfo.date_time)
            large = []
            file_size = zinfo.file_size
            compress_size = zinfo.compress_size
            header_offset = zinfo.header_offset
            if file_size > ZIP64_LIMIT or compress_size > ZIP64_LIMIT:
                large += [file_size, compress_size]
                file_size = compress_size = 0xffffffff
            if header_offset > ZIP64_LIMIT:
                large.append(header_offset)
                header_offset = 0xffffffff
            extra = zinfo.extra
            version = 0
            if large:
                extra = (struct.pack('<HH' + 'Q' * len(large), 1, 8 * len(large), *large)
                         + _without_zip64(extra))
                version = ZIP64_VERSION
            filename, flag_bits = zinfo._encode_name()
            self.fp.write(struct.pack(
                _CENTRAL, b"PK\001\002", max(version, zinfo.create_version), zinfo.create_system,
                max(version, zinfo.extract_version), zinfo.reserved, flag_bits, zinfo.compress_type,
                time_field, date_field, zinfo.CRC, compress_size, file_size, len(filename),
                len(extra), len(zinfo.comment), 0, zinfo.internal_attr, zinfo.external_attr,
                header_offset) + filename + extra + zinfo.comment)
        end = self.fp.tell()
        count = len(self.filelist)
        offset = self.start_dir
        size = end - offset
        problem = None
        if count > ZIP_FILECOUNT_LIMIT:
            problem = "Files count"
        elif offset > ZIP64_LIMIT:
            problem = "Central directory offset"
        elif size > ZIP64_LIMIT:
            problem = "Central directory size"
        if problem:
            if not self._allowZip64:
                raise LargeZipFile(problem + " would require ZIP64 extensions")
            self.fp.write(struct.pack(_END64, b"PK\006\006", _END64_SIZE - 12, 45, 45, 0, 0,
                                      count, count, size, offset))
            self.fp.write(struct.pack(_END64_LOCATOR, b"PK\006\007", 0, end, 1))
            count = min(count, 0xFFFF)
            size = min(size, 0xFFFFFFFF)
            offset = min(offset, 0xFFFFFFFF)
        self.fp.write(struct.pack(_END, b"PK\005\006", 0, 0, count, count, size, offset,
                                  len(self._comment)) + self._comment)
        if self.mode == "a":
            self.fp.truncate()
        self.fp.flush()

    def _release(self, stream=None):
        # Open entries keep the file, even when the archive is closed.
        if stream is not None:
            self._stream = stream
        self._users -= 1
        if self._users == 0 and not self._filePassed:
            (self.fp or self._stream).close()
