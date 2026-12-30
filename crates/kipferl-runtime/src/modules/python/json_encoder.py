# Copyright (c) 2001 Python Software Foundation; All Rights Reserved.
# Adapted for Kipferl from CPython 3.12 Lib/json/encoder.py; see LICENSE-PSF.txt.
# The encoder itself is written in Rust.
import _json
from _json import encode_basestring, encode_basestring_ascii

INFINITY = float('inf')


class JSONEncoder:
    item_separator = ', '
    key_separator = ': '

    def __init__(self, *, skipkeys=False, ensure_ascii=True,
                 check_circular=True, allow_nan=True, sort_keys=False,
                 indent=None, separators=None, default=None):
        self.skipkeys = skipkeys
        self.ensure_ascii = ensure_ascii
        self.check_circular = check_circular
        self.allow_nan = allow_nan
        self.sort_keys = sort_keys
        self.indent = indent
        if separators is not None:
            self.item_separator, self.key_separator = separators
        elif indent is not None:
            self.item_separator = ','
        if default is not None:
            self.default = default

    def default(self, o):
        raise TypeError(f'Object of type {type(o).__name__} is not JSON serializable')

    def encode(self, o):
        if isinstance(o, str):
            if self.ensure_ascii:
                return encode_basestring_ascii(o)
            return encode_basestring(o)
        return ''.join(self.iterencode(o, _one_shot=True))

    def iterencode(self, o, _one_shot=False):
        if _one_shot:
            return iter([self._write(o, None)])
        return self._chunks(o, 0, {} if self.check_circular else None)

    def _chunks(self, o, level, markers):
        # The chunks have the borders of CPython's encoder in Python.
        is_list = isinstance(o, (list, tuple))
        if o is None or isinstance(o, (str, int, float)):
            yield self._write(o, None)
            return
        if not o and is_list:
            yield '[]'
            return
        is_dict = isinstance(o, dict)
        if not o and is_dict:
            yield '{}'
            return
        if markers is not None:
            markerid = id(o)
            if markerid in markers:
                raise ValueError('Circular reference detected')
            markers[markerid] = o
        if is_list:
            yield from self._list_chunks(o, level, markers)
        elif is_dict:
            yield from self._dict_chunks(o, level, markers)
        else:
            default = self.default
            yield from self._chunks(default(o), level, markers)
        if markers is not None:
            del markers[markerid]

    def _line_start(self, level):
        indent = self.indent
        if indent is None:
            return ''
        if not isinstance(indent, str):
            indent = ' ' * indent
        return '\n' + indent * level

    def _list_chunks(self, values, level, markers):
        start = self._line_start(level + 1)
        buf = '[' + start
        separator = self.item_separator + start
        for value in values:
            if value is None or isinstance(value, (str, int, float)):
                yield buf + self._write(value, None)
            else:
                yield buf
                yield from self._chunks(value, level + 1, markers)
            buf = separator
        if self.indent is not None:
            yield self._line_start(level)
        yield ']'

    def _dict_chunks(self, values, level, markers):
        yield '{'
        start = self._line_start(level + 1)
        if self.indent is not None:
            yield start
        separator = self.item_separator + start
        first = True
        for key, value in sorted(values.items()) if self.sort_keys else values.items():
            if not isinstance(key, str):
                if key is None or isinstance(key, (int, float)):
                    key = self._write(key, None)
                elif self.skipkeys:
                    continue
                else:
                    raise TypeError('keys must be str, int, float, bool or None, '
                                    f'not {key.__class__.__name__}')
            if first:
                first = False
            else:
                yield separator
            yield self._write(key, None)
            yield self.key_separator
            yield from self._chunks(value, level + 1, markers)
        if self.indent is not None:
            yield self._line_start(level)
        yield '}'

    def _write(self, o, write):
        indent = self.indent
        if indent is not None and not isinstance(indent, str):
            indent = ' ' * indent
        return _json.encode(o, self.default, self.skipkeys, self.ensure_ascii,
                            self.check_circular, self.allow_nan, indent,
                            self.item_separator, self.key_separator, self.sort_keys, write)
