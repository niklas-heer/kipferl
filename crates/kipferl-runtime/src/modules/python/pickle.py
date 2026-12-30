"""Write objects as bytes and read them back.

See https://docs.python.org/3.12/library/pickle.html
"""

__all__ = ["PickleError", "PicklingError", "UnpicklingError", "Pickler",
           "Unpickler", "dump", "dumps", "load", "loads"]

from operator import index as _index

format_version = "4.0"
compatible_formats = ["1.0", "1.1", "1.2", "1.3", "2.0", "3.0", "4.0", "5.0"]
HIGHEST_PROTOCOL = 5
DEFAULT_PROTOCOL = 4


class PickleError(Exception):
    pass


class PicklingError(PickleError):
    pass


class UnpicklingError(PickleError):
    pass


for _class in (PickleError, PicklingError, UnpicklingError):
    _class.__module__ = "_pickle"
del _class


def _protocol(protocol, buffer_callback):
    protocol = DEFAULT_PROTOCOL if protocol is None else _index(protocol)
    if protocol < 0:
        protocol = HIGHEST_PROTOCOL
    elif protocol > HIGHEST_PROTOCOL:
        raise ValueError(f"pickle protocol must be <= {HIGHEST_PROTOCOL}")
    if buffer_callback is not None and protocol < 5:
        raise ValueError("buffer_callback needs protocol >= 5")
    return protocol


def _check_text(function, encoding, errors):
    for name, value in (("encoding", encoding), ("errors", errors)):
        if not isinstance(value, str):
            kind = "None" if value is None else type(value).__name__
            raise TypeError(f"{function}() argument '{name}' must be str, not {kind}")


def _writer(file):
    write = getattr(file, "write", None)
    if write is None:
        raise TypeError("file must have a 'write' attribute")
    return write


def _reader(file):
    read = getattr(file, "read", None)
    readline = getattr(file, "readline", None)
    if read is None or readline is None:
        raise TypeError("file must have 'read' and 'readline' attributes")
    return read, readline, getattr(file, "peek", None)


def _new_memo():
    # The positions of values, and the values, which must stay alive.
    return _new_positions(), []


class Pickler:
    fast = 0

    def __init__(self, file, protocol=None, fix_imports=True, buffer_callback=None):
        self._protocol = _protocol(protocol, buffer_callback)
        self.bin = int(self._protocol > 0)
        self._file_write = _writer(file)
        self._fix_imports = bool(fix_imports)
        self._memo, self._kept = _new_memo()

    def dump(self, obj, /):
        if getattr(self, "_file_write", None) is None:
            name = type(self).__name__
            raise PicklingError(f"Pickler.__init__() was not called by {name}.__init__()")
        self._file_write(_write(obj, self._protocol, self._fix_imports, self, self._memo, self._kept))

    def clear_memo(self):
        self._memo, self._kept = _new_memo()


class Unpickler:
    def __init__(self, file, *, fix_imports=True, encoding="ASCII", errors="strict", buffers=()):
        _check_text("Unpickler", encoding, errors)
        self._source = _reader(file)
        self._options = bool(fix_imports), encoding, errors
        self._buffers = _iterator(buffers)
        self._memo = {}

    def load(self):
        source = getattr(self, "_source", None)
        if source is None:
            name = type(self).__name__
            raise UnpicklingError(f"Unpickler.__init__() was not called by {name}.__init__()")
        return _read(None, source, *self._options, self._buffers, self, self._memo)

    def find_class(self, module_name, global_name, /):
        return _find_class(module_name, global_name, self._options[0])


def _iterator(buffers):
    # The default is an empty tuple, which stands for no argument.
    return None if buffers is None or buffers == () else iter(buffers)


def dumps(obj, protocol=None, *, fix_imports=True, buffer_callback=None):
    return _write(obj, _protocol(protocol, buffer_callback), bool(fix_imports), None, *_new_memo())


def dump(obj, file, protocol=None, *, fix_imports=True, buffer_callback=None):
    protocol = _protocol(protocol, buffer_callback)
    write = _writer(file)
    write(_write(obj, protocol, bool(fix_imports), None, *_new_memo()))


def loads(data, /, *, fix_imports=True, encoding="ASCII", errors="strict", buffers=()):
    _check_text("loads", encoding, errors)
    buffers = _iterator(buffers)
    return _read(data, None, bool(fix_imports), encoding, errors, buffers, None, {})


def load(file, *, fix_imports=True, encoding="ASCII", errors="strict", buffers=()):
    _check_text("load", encoding, errors)
    source = _reader(file)
    buffers = _iterator(buffers)
    return _read(None, source, bool(fix_imports), encoding, errors, buffers, None, {})
