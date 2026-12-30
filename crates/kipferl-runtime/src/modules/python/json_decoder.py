# Copyright (c) 2001 Python Software Foundation; All Rights Reserved.
# Adapted for Kipferl from CPython 3.12 Lib/json/decoder.py; see LICENSE-PSF.txt.
# The scanner itself is written in Rust.
import _json
from _json import scanstring

__all__ = ['JSONDecoder', 'JSONDecodeError']

NaN = float('nan')
PosInf = float('inf')
NegInf = float('-inf')


class JSONDecodeError(ValueError):
    def __init__(self, msg, doc, pos):
        before = doc[:pos].split('\n')
        lineno = len(before)
        colno = len(before[-1]) + 1
        errmsg = '%s: line %d column %d (char %d)' % (msg, lineno, colno, pos)
        ValueError.__init__(self, errmsg)
        self.msg = msg
        self.doc = doc
        self.pos = pos
        self.lineno = lineno
        self.colno = colno

    def __reduce__(self):
        return self.__class__, (self.msg, self.doc, self.pos)


class Scanner:
    """Reads one value. It keeps the options that the decoder had when it was made."""

    def __init__(self, context):
        self._options = (context.strict, context.object_hook, context.object_pairs_hook,
                         context.parse_float, context.parse_int, context.parse_constant)

    def __call__(self, string, idx):
        return _json.scan(string, idx, *self._options)

    def __reduce_ex__(self, protocol):
        raise TypeError("cannot pickle '%s' object" % ("Scanner" if protocol < 2 else "_json.Scanner"))


class JSONDecoder:
    def __init__(self, *, object_hook=None, parse_float=None,
                 parse_int=None, parse_constant=None, strict=True,
                 object_pairs_hook=None):
        self.object_hook = object_hook
        self.parse_float = parse_float
        self.parse_int = parse_int
        self.parse_constant = parse_constant
        self.strict = strict
        self.object_pairs_hook = object_pairs_hook
        self.scan_once = Scanner(self)

    def decode(self, s):
        obj, end = self.raw_decode(s, idx=_json.skip_blank(s, 0))
        end = _json.skip_blank(s, end)
        if end != len(s):
            raise JSONDecodeError("Extra data", s, end)
        return obj

    def raw_decode(self, s, idx=0):
        return self.scan_once(s, idx)
