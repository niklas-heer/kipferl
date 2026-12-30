"""Common string operations.

See https://docs.python.org/3.12/library/string.html

This is Lib/string.py of CPython 3.12 without comments. Copyright (c) 2001-2023
Python Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""


__all__ = ["ascii_letters", "ascii_lowercase", "ascii_uppercase", "capwords",
           "digits", "hexdigits", "octdigits", "printable", "punctuation",
           "whitespace", "Formatter", "Template"]

whitespace = ' \t\n\r\v\f'
ascii_lowercase = 'abcdefghijklmnopqrstuvwxyz'
ascii_uppercase = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'
ascii_letters = ascii_lowercase + ascii_uppercase
digits = '0123456789'
hexdigits = digits + 'abcdef' + 'ABCDEF'
octdigits = '01234567'
punctuation = r"""!"#$%&'()*+,-./:;<=>?@[\]^_`{|}~"""
printable = digits + ascii_letters + punctuation + whitespace

def capwords(s, sep=None):
    return (sep or ' ').join([word.capitalize() for word in s.split(sep)])

import re as _re

_sentinel_dict = {}

class Template:

    delimiter = '$'
    idpattern = r'(?a:[_a-z][_a-z0-9]*)'
    braceidpattern = None
    flags = _re.IGNORECASE

    def __init_subclass__(cls):
        _prepare(cls)

    def __init__(self, template):
        self.template = template

    def _invalid(self, mo):
        i = mo.start('invalid')
        lines = self.template[:i].splitlines(True)
        if not lines:
            colno = 1
            lineno = 1
        else:
            colno = i - len(''.join(lines[:-1]))
            lineno = len(lines)
        raise ValueError('Invalid placeholder in string: line %d, col %d' %
                         (lineno, colno))

    def substitute(self, mapping=_sentinel_dict, /, **kws):
        if mapping is _sentinel_dict:
            mapping = kws
        elif kws:
            from collections import ChainMap
            mapping = ChainMap(kws, mapping)
        def convert(mo):
            named = mo.group('named') or mo.group('braced')
            if named is not None:
                return str(mapping[named])
            if mo.group('escaped') is not None:
                return self.delimiter
            if mo.group('invalid') is not None:
                self._invalid(mo)
            raise ValueError('Unrecognized named group in pattern',
                             self.pattern)
        return self.pattern.sub(convert, self.template)

    def safe_substitute(self, mapping=_sentinel_dict, /, **kws):
        if mapping is _sentinel_dict:
            mapping = kws
        elif kws:
            from collections import ChainMap
            mapping = ChainMap(kws, mapping)
        def convert(mo):
            named = mo.group('named') or mo.group('braced')
            if named is not None:
                try:
                    return str(mapping[named])
                except KeyError:
                    return mo.group()
            if mo.group('escaped') is not None:
                return self.delimiter
            if mo.group('invalid') is not None:
                return mo.group()
            raise ValueError('Unrecognized named group in pattern',
                             self.pattern)
        return self.pattern.sub(convert, self.template)

    def is_valid(self):
        for mo in self.pattern.finditer(self.template):
            if mo.group('invalid') is not None:
                return False
            if (mo.group('named') is None
                and mo.group('braced') is None
                and mo.group('escaped') is None):
                raise ValueError('Unrecognized named group in pattern',
                    self.pattern)
        return True

    def get_identifiers(self):
        ids = []
        for mo in self.pattern.finditer(self.template):
            named = mo.group('named') or mo.group('braced')
            if named is not None and named not in ids:
                ids.append(named)
            elif (named is None
                and mo.group('invalid') is None
                and mo.group('escaped') is None):
                raise ValueError('Unrecognized named group in pattern',
                    self.pattern)
        return ids

def _prepare(cls):
    if 'pattern' in cls.__dict__:
        pattern = cls.pattern
    else:
        delim = _re.escape(cls.delimiter)
        id = cls.idpattern
        bid = cls.braceidpattern or cls.idpattern
        pattern = (f"{delim}(?:(?P<escaped>{delim})|(?P<named>{id})|"
                   f"{{(?P<braced>{bid})}}|(?P<invalid>))")
    cls.pattern = _re.compile(pattern, cls.flags | _re.VERBOSE)


_prepare(Template)

def _parse_fields(text):
    # The pieces of a format string: literal text, field name, format
    # specification and conversion.
    position = 0
    size = len(text)
    while position < size:
        begin = position
        while position < size and text[position] not in "{}":
            position += 1
        if position == size:
            yield text[begin:], None, None, None
            return
        brace = text[position]
        position += 1
        if text[position:position + 1] == brace:
            yield text[begin:position], None, None, None
            position += 1
            continue
        if brace == "}":
            raise ValueError("Single '}' encountered in format string")
        if position == size:
            raise ValueError("Single '{' encountered in format string")
        literal = text[begin:position - 1]
        name, spec, conversion, position = _parse_field(text, position)
        yield literal, name, spec, conversion


def _parse_field(text, position):
    size = len(text)
    begin = position
    character = ""
    while position < size:
        character = text[position]
        position += 1
        if character == "{":
            raise ValueError("unexpected '{' in field name")
        if character == "[":
            while position < size and text[position] != "]":
                position += 1
        elif character in "}:!":
            break
    name = text[begin:position - 1]
    if character == "}":
        return name, "", None, position
    if character not in (":", "!"):
        raise ValueError("expected '}' before end of string")
    conversion = None
    if character == "!":
        if position == size:
            raise ValueError("end of string while looking for conversion specifier")
        conversion = text[position]
        position += 1
        if position < size:
            character = text[position]
            position += 1
            if character == "}":
                return name, "", conversion, position
            if character != ":":
                raise ValueError("expected ':' after conversion specifier")
    begin = position
    depth = 1
    while position < size:
        character = text[position]
        position += 1
        if character == "{":
            depth += 1
        elif character == "}":
            depth -= 1
            if depth == 0:
                return name, text[begin:position - 1], conversion, position
    raise ValueError("unmatched '{' in format spec")


def _split_field_name(name):
    # The first part, and the attributes and items after it.
    end = len(name)
    for position, character in enumerate(name):
        if character in ".[":
            end = position
            break
    first = name[:end]
    parts = []
    while end < len(name):
        if name[end] == ".":
            stop = end + 1
            while stop < len(name) and name[stop] not in ".[":
                stop += 1
            part = name[end + 1:stop]
            parts.append((True, part))
        elif name[end] == "[":
            stop = name.find("]", end)
            if stop < 0:
                raise ValueError("Missing ']' in format string")
            part = name[end + 1:stop]
            stop += 1
            parts.append((False, int(part) if part.isdigit() else part))
        else:
            raise ValueError("Only '.' or '[' may follow ']' in format field specifier")
        if not part:
            raise ValueError("Empty attribute in format string")
        end = stop
    return int(first) if first.isdigit() else first, parts


class Formatter:
    def format(self, format_string, /, *args, **kwargs):
        return self.vformat(format_string, args, kwargs)

    def vformat(self, format_string, args, kwargs):
        used_args = set()
        result, _ = self._vformat(format_string, args, kwargs, used_args, 2)
        self.check_unused_args(used_args, args, kwargs)
        return result

    def _vformat(self, format_string, args, kwargs, used_args, recursion_depth,
                 auto_arg_index=0):
        if recursion_depth < 0:
            raise ValueError('Max string recursion exceeded')
        result = []
        for literal_text, field_name, format_spec, conversion in \
                self.parse(format_string):

            if literal_text:
                result.append(literal_text)

            if field_name is not None:

                if field_name == '':
                    if auto_arg_index is False:
                        raise ValueError('cannot switch from manual field '
                                         'specification to automatic field '
                                         'numbering')
                    field_name = str(auto_arg_index)
                    auto_arg_index += 1
                elif field_name.isdigit():
                    if auto_arg_index:
                        raise ValueError('cannot switch from manual field '
                                         'specification to automatic field '
                                         'numbering')
                    auto_arg_index = False

                obj, arg_used = self.get_field(field_name, args, kwargs)
                used_args.add(arg_used)

                obj = self.convert_field(obj, conversion)

                format_spec, auto_arg_index = self._vformat(
                    format_spec, args, kwargs,
                    used_args, recursion_depth-1,
                    auto_arg_index=auto_arg_index)

                result.append(self.format_field(obj, format_spec))

        return ''.join(result), auto_arg_index

    def get_value(self, key, args, kwargs):
        if isinstance(key, int):
            return args[key]
        else:
            return kwargs[key]

    def check_unused_args(self, used_args, args, kwargs):
        pass

    def format_field(self, value, format_spec):
        return format(value, format_spec)

    def convert_field(self, value, conversion):
        if conversion is None:
            return value
        elif conversion == 's':
            return str(value)
        elif conversion == 'r':
            return repr(value)
        elif conversion == 'a':
            return ascii(value)
        raise ValueError("Unknown conversion specifier {0!s}".format(conversion))

    def parse(self, format_string):
        return _parse_fields(format_string)

    def get_field(self, field_name, args, kwargs):
        first, rest = _split_field_name(field_name)

        obj = self.get_value(first, args, kwargs)

        for is_attr, i in rest:
            if is_attr:
                obj = getattr(obj, i)
            else:
                obj = obj[i]

        return obj, first
