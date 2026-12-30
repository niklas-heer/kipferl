"""Support for enumerations.

See https://docs.python.org/3.12/library/enum.html

Flags, error messages and value lookup follow Lib/enum.py of CPython 3.12. Copyright
(c) 2001-2023 Python Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.

The engine has no metaclasses. `Enum.__init_subclass__` turns the finished class body
into members, and the operations on an enum class itself, such as `len(Color)`, are
methods of `type` that ask whether the class is an enum. Classes cannot extend `int`
and `str` either, so members of IntEnum and StrEnum hold their value in
`_kipferl_native` and pass operations on to it.
"""

import abc
import builtins as bltns
import operator
import sys
from types import MappingProxyType

__all__ = [
    'Enum', 'IntEnum', 'StrEnum', 'Flag', 'IntFlag', 'ReprEnum',
    'auto', 'unique', 'property', 'verify', 'member', 'nonmember',
    'FlagBoundary', 'STRICT', 'CONFORM', 'EJECT', 'KEEP',
    'EnumCheck', 'CONTINUOUS', 'NAMED_FLAGS', 'UNIQUE',
    'global_flag_repr', 'global_enum_repr', 'global_str', 'global_enum',
]

property = bltns.property
_function = type(lambda: None)
class _auto_null:
    def __repr__(self):
        return "_auto_null"


# The class has no name any more, so pickle refuses auto(), as in CPython.
_auto_null = _auto_null()
_classes = {}


class nonmember:
    """Protects item from becoming an Enum member during class creation."""

    def __init__(self, value):
        self.value = value


class member:
    """Forces item to become an Enum member during class creation."""

    def __init__(self, value):
        self.value = value


class auto:
    """Instances are replaced with an appropriate value in Enum class suites."""

    def __init__(self, value=_auto_null):
        self.value = value

    def __repr__(self):
        return "auto(%r)" % (self.value,)

    # A class body may combine flags that get their values only when it is complete.
    def __or__(self, other):
        return _Combined(operator.or_, self, other)

    def __ror__(self, other):
        return _Combined(operator.or_, other, self)

    def __and__(self, other):
        return _Combined(operator.and_, self, other)

    def __rand__(self, other):
        return _Combined(operator.and_, other, self)

    def __xor__(self, other):
        return _Combined(operator.xor, self, other)

    def __rxor__(self, other):
        return _Combined(operator.xor, other, self)

    def __add__(self, other):
        return _Combined(operator.add, self, other)

    def __radd__(self, other):
        return _Combined(operator.add, other, self)

    def __invert__(self):
        return _Combined(operator.invert, self)


class _Combined(auto):
    def __init__(self, function, *operands):
        self.value = _auto_null
        self._function = function
        self._operands = operands

    def _resolve(self):
        return self._function(*[_resolved(item) for item in self._operands])


def _resolved(item):
    if isinstance(item, _Combined) and item.value is _auto_null:
        return item._resolve()
    return item.value if isinstance(item, auto) else item


def _is_descriptor(obj):
    return (isinstance(obj, (_function, bltns.property, staticmethod, classmethod))
            or hasattr(obj, '__get__') or hasattr(obj, '__set__')
            or hasattr(obj, '__delete__'))


def _is_dunder(name):
    return (len(name) > 4 and name[:2] == name[-2:] == '__'
            and name[2] != '_' and name[-3] != '_')


def _is_sunder(name):
    return (len(name) > 2 and name[0] == name[-1] == '_'
            and name[1] != '_' and name[-2] != '_')


def _is_private(cls_name, name):
    pattern = '_%s__' % (cls_name, )
    return (len(name) > len(pattern) and name.startswith(pattern)
            and name[len(pattern)] != '_'
            and (name[-1] != '_' or name[-2] != '_'))


def _is_single_bit(num):
    return num != 0 and num & (num - 1) == 0


def _iter_bits_lsb(num):
    if num < 0:
        raise ValueError('%r is not a positive integer' % num)
    while num:
        b = num & (~num + 1)
        yield b
        num ^= b


def show_flag_values(value):
    """The single bits of a flag or integer."""
    return list(_iter_bits_lsb(value._value_ if isinstance(value, Enum) else value))


def bin(num, max_bits=None):
    """Like built-in bin(), except negative values are represented in
    twos-complement, and the leading bit always indicates sign."""
    ceiling = 2 ** num.bit_length()
    if num >= 0:
        s = bltns.bin(num + ceiling).replace('1', '0', 1)
    else:
        s = bltns.bin(~num ^ (ceiling - 1) + ceiling)
    sign = s[:3]
    digits = s[3:]
    if max_bits is not None and len(digits) < max_bits:
        digits = (sign[-1] * max_bits + digits)[-max_bits:]
    return "%s %s" % (sign, digits)


def _high_bit(value):
    return value.bit_length() - 1


_ALLOWED_SUNDERS = ('_order_', '_generate_next_value_', '_numeric_repr_', '_missing_',
                    '_ignore_', '_iter_member_', '_iter_member_by_value_',
                    '_iter_member_by_def_')


def _split_body(cls):
    """Find the members in a class body, and the values of auto()."""
    body = cls.__dict__
    ignore = body.get('_ignore_', None)
    if ignore is None:
        ignore = []
    else:
        if isinstance(ignore, str):
            ignore = ignore.replace(',', ' ').split()
        cls._ignore_ = ignore
    generate = cls._generate_next_value_
    found = []
    last_values = []
    for name, value in list(body.items()):
        if name in ignore:
            delattr(cls, name)
            continue
        if isinstance(value, nonmember):
            setattr(cls, name, value.value)
            continue
        if _is_sunder(name):
            if name not in _ALLOWED_SUNDERS:
                raise ValueError('_sunder_ names, such as %r, are reserved for '
                                 'future use' % (name, ))
            continue
        if _is_private(cls.__name__, name) or _is_dunder(name):
            continue
        if isinstance(value, member):
            value = value.value
        elif _is_descriptor(value):
            continue
        if name == 'mro':
            raise ValueError("invalid enum member name(s) 'mro'")
        parts = value if type(value) is tuple else (value,)
        if any([isinstance(part, auto) for part in parts]):
            ready = []
            for part in parts:
                if isinstance(part, auto):
                    if part.value is _auto_null:
                        if isinstance(part, _Combined):
                            part.value = part._resolve()
                        else:
                            part.value = generate(name, 1, len(found), last_values[:])
                    part = part.value
                    last_values.append(part)
                ready.append(part)
            value = tuple(ready) if type(value) is tuple else ready[0]
        else:
            last_values.append(value)
        found.append((name, value))
    return found


def _move_hook(cls, name, kept):
    """Members are ready before a program can call the class, so its own __new__ and
    __init__ only run while the class is created."""
    if name in cls.__dict__:
        hook = getattr(cls, name)
        delattr(cls, name)
        setattr(cls, kept, hook)


def _find(cls, value):
    """The member with a value, or nothing."""
    try:
        return cls._value2member_map_.get(value)
    except TypeError:
        for name, item in cls._member_map_.items():
            if item._value_ == value:
                return item
    return None


def _new_plain_member(cls, value=_auto_null):
    self = object.__new__(cls)
    if cls._member_type_ is not object:
        self._kipferl_native = value
    return self


def _add_member(cls, name, value):
    kind = cls._member_type_
    args = value if type(value) is tuple else (value,)
    make = cls._new_member_
    if make is None:
        if kind is object:
            item = object.__new__(cls)
        else:
            item = _new_plain_member(cls, _convert(kind, args))
            item._value_ = item._kipferl_native
    else:
        item = make(cls, *args)
    if not hasattr(item, '_value_'):
        item._value_ = value if kind is object else _convert(kind, args)
    if kind is not object:
        item._kipferl_native = item._value_
    value = item._value_
    item._name_ = name
    item.__objclass__ = cls
    item._sort_order_ = len(cls._member_names_)
    if cls._member_init_ is not None:
        cls._member_init_(item, *args)
    known = _find(cls, value)
    if known is not None:
        item = known
    elif cls._is_flag_:
        if _is_single_bit(value) if isinstance(value, int) else False:
            cls._member_names_.append(name)
    else:
        cls._member_names_.append(name)
    if cls._is_flag_:
        if not isinstance(value, int):
            raise TypeError('Flag members must be integers, not %r' % (value, ))
        cls._flag_mask_ |= value
        if _is_single_bit(value):
            cls._singles_mask_ |= value
        cls._all_bits_ = 2 ** cls._flag_mask_.bit_length() - 1
    setattr(cls, name, item)
    cls._member_map_[name] = item
    try:
        cls._value2member_map_.setdefault(value, item)
    except TypeError:
        cls._unhashable_values_.append(value)


def _convert(kind, args):
    if kind is str:
        if len(args) > 3:
            raise TypeError('too many arguments for str(): %r' % (args, ))
        if len(args) == 1 and not isinstance(args[0], str):
            raise TypeError('%r is not a string' % (args[0], ))
        if len(args) >= 2 and not isinstance(args[1], str):
            raise TypeError('encoding must be a string, not %r' % (args[1], ))
    value = kind(*args)
    return value


def _check_order(cls, order):
    if isinstance(order, str):
        order = order.replace(',', ' ').split()
    if cls._is_flag_:
        order = [name for name in order
                 if name not in cls._member_map_ or _is_single_bit(cls._member_map_[name]._value_)]
    order = [name for name in order
             if name not in cls._member_map_ or name in cls._member_names_]
    if order != cls._member_names_:
        raise TypeError('member order does not match _order_:\n  %r\n  %r'
                        % (cls._member_names_, order))


def _read_only(name):
    def refuse(self, value):
        raise AttributeError("<enum 'Enum'> cannot set attribute %r" % (name, ))
    return refuse


class Enum:
    """Create a collection of name/value pairs."""

    _member_type_ = object
    _new_member_ = None
    _member_init_ = None
    _is_flag_ = False
    _boundary_ = None
    _member_map_ = {}
    _member_names_ = []
    __members__ = MappingProxyType(_member_map_)

    def __init_subclass__(cls, boundary=None, **kwds):
        parent = cls.__base__
        if parent._member_map_:
            raise TypeError("<enum %r> cannot extend %r" % (cls.__name__, parent))
        found = _split_body(cls)
        _move_hook(cls, '__new__', '_new_member_')
        _move_hook(cls, '__init__', '_member_init_')
        cls._member_names_ = []
        cls._member_map_ = {}
        cls._value2member_map_ = {}
        cls._unhashable_values_ = []
        cls.__members__ = MappingProxyType(cls._member_map_)
        _classes[cls] = True
        if boundary is not None:
            cls._boundary_ = boundary
        if cls._is_flag_:
            cls._flag_mask_ = 0
            cls._singles_mask_ = 0
            cls._all_bits_ = 0
        for name, value in found:
            _add_member(cls, name, value)
        if cls._is_flag_:
            values = [cls._member_map_[name]._value_ for name in cls._member_names_]
            cls._in_order_ = values == sorted(values)
        order = cls.__dict__.get('_order_', None)
        if order is not None:
            delattr(cls, '_order_')
            _check_order(cls, order)

    def __new__(cls, value, names=_auto_null, *values, module=None, qualname=None,
                type=None, start=1, boundary=None):
        if not cls._member_map_:
            if names is _auto_null and type is None:
                raise TypeError(f"{cls} has no members; specify `names=()` if you meant "
                                "to create a new, empty, enum")
            return _create(cls, value, () if names is _auto_null else names, module, type,
                           start, boundary)
        if names is not _auto_null:
            value = (value, names) + values
        if bltns.type(value) is cls:
            return value
        found = _find(cls, value)
        if found is not None:
            return found
        failure = None
        result = None
        try:
            result = cls._missing_(value)
        except Exception as error:
            failure = error
        if isinstance(result, cls):
            return result
        if cls._is_flag_ and cls._boundary_ is EJECT and isinstance(result, int):
            return result
        invalid = ValueError("%r is not a valid %s" % (value, cls.__qualname__))
        if result is None and failure is None:
            raise invalid
        if failure is None:
            failure = TypeError('error in %s._missing_: returned %r instead of None or '
                                'a valid member' % (cls.__name__, result))
        if not isinstance(failure, ValueError):
            failure.__context__ = invalid
        raise failure

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        """Generate the next value when not given."""
        if not last_values:
            return start
        try:
            last_value = sorted(last_values)[-1]
        except TypeError:
            import warnings
            warnings.warn("In 3.13 the default `auto()`/`_generate_next_value_` will "
                          "require all values to be sortable and support adding +1\n"
                          "and the value returned will be the largest value in the "
                          "enum incremented by 1", DeprecationWarning, stacklevel=3)
            for last_value in last_values[::-1]:
                try:
                    return last_value + 1
                except TypeError:
                    pass
            return start
        try:
            return last_value + 1
        except TypeError:
            raise TypeError('unable to increment %r' % (last_value, )) from None

    @classmethod
    def _missing_(cls, value):
        return None

    name = property(lambda self: self._name_, _read_only('name'))
    value = property(lambda self: self._value_, _read_only('value'))

    def __repr__(self):
        return "<%s.%s: %s>" % (type(self).__name__, self._name_, repr(self._value_))

    def __str__(self):
        return "%s.%s" % (type(self).__name__, self._name_)

    def __format__(self, format_spec):
        return format(str(self), format_spec)

    def __eq__(self, other):
        return self is other

    def __ne__(self, other):
        return self is not other

    def __hash__(self):
        return hash(self._name_)

    def __reduce_ex__(self, proto):
        return self.__class__, (self._value_, )

    def __copy__(self):
        return self

    def __deepcopy__(self, memo):
        return self


_classes[Enum] = True


def _create(base, class_name, names, module, kind, start, boundary):
    """Create a new enum class from names, as `Enum('Color', 'RED GREEN')` does."""
    if kind is not None:
        base = _mixed(base, kind)
    if isinstance(names, str):
        names = names.replace(',', ' ').split()
    if isinstance(names, (tuple, list)) and names and isinstance(names[0], str):
        given, names, last_values = names, [], []
        for count, name in enumerate(given):
            value = base._generate_next_value_(name, start, count, last_values[:])
            last_values.append(value)
            names.append((name, value))
    entries = []
    for item in names:
        entries.append((item, names[item]) if isinstance(item, str) else tuple(item))
    lines = ["class %s(_base, boundary=_boundary):" % class_name, "    pass"]
    if not class_name.isidentifier():
        raise ValueError('an enum class needs an identifier as its name, not %r' % (class_name, ))
    for index, (name, value) in enumerate(entries):
        if not name.isidentifier():
            raise ValueError('an enum member needs an identifier as its name, not %r' % (name, ))
        lines.append("    %s = _entries[%d][1]" % (name, index))
    scope = {"_base": base, "_boundary": boundary, "_entries": entries,
             "__name__": module or "__main__"}
    exec("\n".join(lines), scope)
    return scope[class_name]


def _native(value):
    kind = type(value)
    if kind is int or kind is str or kind is float:
        return value
    return _kipferl_held(value)


def _binary(function):
    return lambda self, other: function(self._kipferl_native, _native(other))


def _reflected(function):
    return lambda self, other: function(_native(other), self._kipferl_native)


def _unary(function):
    return lambda self: function(self._kipferl_native)


def _delegate(cls):
    """Let members of a class behave like the number or text that they hold."""
    kind = cls._member_type_

    def missing_attribute(self, name):
        if name[:1] != '_':
            try:
                return getattr(self._kipferl_native, name)
            except AttributeError:
                pass
        raise AttributeError("%r object has no attribute %r" % (type(self).__name__, name))

    cls.__getattr__ = missing_attribute
    for name in ('eq', 'ne', 'lt', 'le', 'gt', 'ge'):
        setattr(cls, '__%s__' % name, _binary(getattr(operator, name)))
    cls.__hash__ = _unary(hash)
    cls.__bool__ = _unary(bool)
    if kind is str:
        cls.__add__ = _binary(operator.add)
        cls.__radd__ = _reflected(operator.add)
        cls.__mul__ = _binary(operator.mul)
        cls.__rmul__ = _binary(operator.mul)
        cls.__mod__ = lambda self, other: self._kipferl_native % other
        cls.__len__ = _unary(len)
        cls.__iter__ = _unary(iter)
        cls.__contains__ = lambda self, other: _native(other) in self._kipferl_native
        cls.__getitem__ = lambda self, index: self._kipferl_native[index]
        return
    names = ['add', 'sub', 'mul', 'truediv', 'floordiv', 'mod', 'pow']
    if kind is int:
        names += ['lshift', 'rshift', 'and_', 'or_', 'xor']
        cls.__index__ = _unary(int)
        cls.__invert__ = _unary(operator.invert)
    for name in names:
        function = getattr(operator, name)
        name = name.rstrip('_')
        setattr(cls, '__%s__' % name, _binary(function))
        setattr(cls, '__r%s__' % name, _reflected(function))
    cls.__divmod__ = _binary(divmod)
    cls.__rdivmod__ = _reflected(divmod)
    cls.__neg__ = _unary(operator.neg)
    cls.__pos__ = _unary(lambda value: value)
    cls.__abs__ = _unary(abs)
    cls.__int__ = _unary(int)
    cls.__float__ = _unary(float)
    cls.__round__ = lambda self, digits=None: round(self._kipferl_native, digits)


_mixtures = {}


def _mixed(base, kind):
    """The base class for `class Name(kind, base)`."""
    if (base, kind) not in _mixtures:
        if kind not in (int, str, float):
            raise TypeError('an enum cannot be mixed with %r yet' % (kind, ))

        class Mixed(base):
            _member_type_ = nonmember(kind)

        _kipferl_holds(Mixed, kind)
        _delegate(Mixed)
        _mixtures[base, kind] = Mixed
    return _mixtures[base, kind]


class ReprEnum(Enum):
    """Only changes the repr(), leaving str() and format() to the mixed-in type."""


class IntEnum(ReprEnum):
    """Enum where members are also (and must be) ints"""

    _member_type_ = nonmember(int)

    def __str__(self):
        return repr(self._value_)

    def __format__(self, format_spec):
        return format(self._value_, format_spec)


_kipferl_holds(IntEnum, int)
_delegate(IntEnum)


class StrEnum(ReprEnum):
    """Enum where members are also (and must be) strings"""

    _member_type_ = nonmember(str)

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        """Return the lower-cased version of the member name."""
        return name.lower()

    def __str__(self):
        return self._value_

    def __format__(self, format_spec):
        return format(self._value_, format_spec)


_kipferl_holds(StrEnum, str)
_delegate(StrEnum)


def _own(cls, name, args):
    """Call a method through its class: dict.__len__(value) finds `type.__len__` first."""
    holder = cls
    while holder is not None:
        method = holder.__dict__.get(name)
        if method is not None:
            return method(*args)
        holder = holder.__base__
    raise AttributeError("type object %r has no attribute %r" % (cls.__name__, name))


def _type_iter(cls, *args):
    if args:
        return _own(cls, '__iter__', args)
    if cls in _classes:
        return iter([cls._member_map_[name] for name in cls._member_names_])
    raise TypeError("'type' object is not iterable")


def _type_reversed(cls, *args):
    if args:
        return _own(cls, '__reversed__', args)
    if cls in _classes:
        return iter([cls._member_map_[name] for name in cls._member_names_[::-1]])
    raise TypeError("'type' object is not reversible")


def _type_len(cls, *args):
    if args:
        return _own(cls, '__len__', args)
    if cls in _classes:
        return len(cls._member_names_)
    raise TypeError("object of type 'type' has no len()")


def _type_contains(cls, value, *args):
    if args:
        return _own(cls, '__contains__', (value, *args))
    if cls not in _classes:
        raise TypeError("argument of type 'type' is not iterable")
    if isinstance(value, cls):
        return True
    try:
        cls(value)
        return True
    except ValueError:
        return value in cls._unhashable_values_


_plain_getitem = type.__getitem__
_plain_repr = type.__repr__


def _type_getitem(cls, name, *args):
    if args:
        return _own(cls, '__getitem__', (name, *args))
    if cls in _classes:
        return cls._member_map_[name]
    return _plain_getitem(cls, name)


def _type_repr(cls, *args):
    if args:
        return _own(cls, '__repr__', args)
    if cls in _classes:
        return "<%s %r>" % ("flag" if cls._is_flag_ else "enum", cls.__name__)
    return _plain_repr(cls)


type.__iter__ = _type_iter
type.__reversed__ = _type_reversed
type.__len__ = _type_len
type.__contains__ = _type_contains
type.__getitem__ = _type_getitem
type.__repr__ = _type_repr
type.__bool__ = lambda cls, *args: _own(cls, '__bool__', args) if args else True


class FlagBoundary(StrEnum):
    """control how out of range values are handled"""

    STRICT = auto()
    CONFORM = auto()
    EJECT = auto()
    KEEP = auto()


STRICT, CONFORM, EJECT, KEEP = FlagBoundary


class Flag(Enum):
    """Support for flags"""

    _is_flag_ = nonmember(True)
    _boundary_ = nonmember(STRICT)
    _in_order_ = nonmember(True)
    _numeric_repr_ = repr

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        """Generate the next value when not given."""
        if not count:
            return start if start is not None else 1
        last_value = max(last_values)
        try:
            high_bit = _high_bit(last_value)
        except Exception:
            raise TypeError('invalid flag value %r' % last_value) from None
        return 2 ** (high_bit + 1)

    @classmethod
    def _iter_member_by_value_(cls, value):
        """Extract all members from the value in definition (i.e. increasing value) order."""
        for val in _iter_bits_lsb(value & cls._flag_mask_):
            yield cls._value2member_map_.get(val)

    @classmethod
    def _iter_member_by_def_(cls, value):
        """Extract all members from the value in definition order."""
        yield from sorted(cls._iter_member_by_value_(value), key=lambda m: m._sort_order_)

    @classmethod
    def _iter_member_(cls, value):
        if cls._in_order_:
            return cls._iter_member_by_value_(value)
        return cls._iter_member_by_def_(value)

    @classmethod
    def _missing_(cls, value):
        """Create a composite member containing all canonical members present in `value`.

        If non-member values are present, result depends on `_boundary_` setting.
        """
        if not isinstance(value, int):
            raise ValueError("%r is not a valid %s" % (value, cls.__qualname__))
        flag_mask = cls._flag_mask_
        singles_mask = cls._singles_mask_
        all_bits = cls._all_bits_
        neg_value = None
        if not ~all_bits <= value <= all_bits or value & (all_bits ^ flag_mask):
            if cls._boundary_ is STRICT:
                max_bits = max(value.bit_length(), flag_mask.bit_length())
                raise ValueError(
                    "%r invalid value %r\n    given %s\n  allowed %s" % (
                        cls, value, bin(value, max_bits), bin(flag_mask, max_bits)))
            elif cls._boundary_ is CONFORM:
                value = value & flag_mask
            elif cls._boundary_ is EJECT:
                return value
            elif cls._boundary_ is KEEP:
                if value < 0:
                    value = max(all_bits + 1, 2 ** (value.bit_length())) + value
            else:
                raise ValueError('%r unknown flag boundary %r' % (cls, cls._boundary_, ))
        if value < 0:
            neg_value = value
            value = all_bits + 1 + value
        unknown = value & ~flag_mask
        aliases = value & ~singles_mask
        member_value = value & singles_mask
        if unknown and cls._boundary_ is not KEEP:
            raise ValueError('%s(%r) -->  unknown values %r [%s]'
                             % (cls.__name__, value, unknown, bin(unknown)))
        pseudo_member = _new_plain_member(cls, value)
        pseudo_member._value_ = value
        if member_value or aliases:
            members = []
            combined_value = 0
            for m in cls._iter_member_(member_value):
                members.append(m)
                combined_value |= m._value_
            if aliases:
                value = member_value | aliases
                for n, pm in cls._member_map_.items():
                    if (not any([pm is m for m in members]) and pm._value_
                            and pm._value_ & value == pm._value_):
                        members.append(pm)
                        combined_value |= pm._value_
            unknown = value ^ combined_value
            pseudo_member._name_ = '|'.join([m._name_ for m in members])
            if not combined_value:
                pseudo_member._name_ = None
            elif unknown and cls._boundary_ is STRICT:
                raise ValueError('%r: no members with value %r' % (cls, unknown))
            elif unknown:
                pseudo_member._name_ += '|%s' % repr(unknown)
        else:
            pseudo_member._name_ = None
        pseudo_member = cls._value2member_map_.setdefault(value, pseudo_member)
        if neg_value is not None:
            cls._value2member_map_[neg_value] = pseudo_member
        return pseudo_member

    def __contains__(self, other):
        """Returns True if self has at least the same flags set as other."""
        if not isinstance(other, type(self)):
            raise TypeError("unsupported operand type(s) for 'in': %r and %r" % (
                type(other).__qualname__, type(self).__qualname__))
        return other._value_ & self._value_ == other._value_

    def __iter__(self):
        """Returns flags in definition order."""
        return iter(list(self._iter_member_(self._value_)))

    def __len__(self):
        return self._value_.bit_count()

    def __repr__(self):
        cls_name = type(self).__name__
        if self._name_ is None:
            return "<%s: %s>" % (cls_name, repr(self._value_))
        return "<%s.%s: %s>" % (cls_name, self._name_, repr(self._value_))

    def __str__(self):
        cls_name = type(self).__name__
        if self._name_ is None:
            return '%s(%r)' % (cls_name, self._value_)
        return "%s.%s" % (cls_name, self._name_)

    def __bool__(self):
        return bool(self._value_)

    def _get_value(self, flag):
        if isinstance(flag, type(self)):
            return flag._value_
        if self._member_type_ is not object and isinstance(flag, self._member_type_):
            return _native(flag)
        return NotImplemented

    def __or__(self, other):
        other_value = self._get_value(other)
        if other_value is NotImplemented:
            return NotImplemented
        return type(self)(self._value_ | other_value)

    def __and__(self, other):
        other_value = self._get_value(other)
        if other_value is NotImplemented:
            return NotImplemented
        return type(self)(self._value_ & other_value)

    def __xor__(self, other):
        other_value = self._get_value(other)
        if other_value is NotImplemented:
            return NotImplemented
        return type(self)(self._value_ ^ other_value)

    def __invert__(self):
        if self._boundary_ in (EJECT, KEEP):
            return type(self)(~self._value_)
        return type(self)(self._singles_mask_ & ~self._value_)

    __rand__ = __and__
    __ror__ = __or__
    __rxor__ = __xor__


class IntFlag(Flag, boundary=KEEP):
    """Support for integer-based Flags"""

    _member_type_ = nonmember(int)

    def __str__(self):
        return repr(self._value_)

    def __format__(self, format_spec):
        return format(self._value_, format_spec)


_kipferl_holds(IntFlag, int)
_delegate(IntFlag)
for _name in ('__or__', '__and__', '__xor__', '__ror__', '__rand__', '__rxor__', '__invert__'):
    setattr(IntFlag, _name, getattr(Flag, _name))


def unique(enumeration):
    """Class decorator for enumerations ensuring unique member values."""
    duplicates = []
    for name, item in enumeration.__members__.items():
        if name != item.name:
            duplicates.append((name, item.name))
    if duplicates:
        alias_details = ', '.join(["%s -> %s" % (alias, name) for (alias, name) in duplicates])
        raise ValueError('duplicate values found in %r: %s' % (enumeration, alias_details))
    return enumeration


class EnumCheck(StrEnum):
    """various conditions to check an enumeration for"""

    CONTINUOUS = "no skipped integer values"
    NAMED_FLAGS = "multi-flag aliases may not contain unnamed flags"
    UNIQUE = "one name per value"


CONTINUOUS, NAMED_FLAGS, UNIQUE = EnumCheck


class verify:
    """Check an enumeration for various constraints. (see EnumCheck)"""

    def __init__(self, *checks):
        self.checks = checks

    def __call__(self, enumeration):
        checks = self.checks
        cls_name = enumeration.__name__
        is_flag = enumeration._is_flag_
        if not is_flag and not issubclass(enumeration, Enum):
            raise TypeError("the 'verify' decorator only works with Enum and Flag")
        for check in checks:
            if check is UNIQUE:
                duplicates = [(name, item.name) for name, item in enumeration.__members__.items()
                              if name != item.name]
                if duplicates:
                    raise ValueError('aliases found in %r: %s' % (enumeration, ', '.join(
                        ["%s -> %s" % (alias, name) for (alias, name) in duplicates])))
            elif check is CONTINUOUS:
                values = sorted(set([e.value for e in enumeration]))
                if len(values) < 2:
                    continue
                low, high = values[0], values[-1]
                if is_flag:
                    missing = [2 ** i for i in range(_high_bit(low) + 1, _high_bit(high))
                               if 2 ** i not in values]
                else:
                    missing = [i for i in range(low + 1, high) if i not in values]
                if missing:
                    raise ValueError(('invalid %s %r: missing values %s' % (
                        'flag' if is_flag else 'enum', cls_name,
                        ', '.join([str(m) for m in missing])))[:256])
            elif check is NAMED_FLAGS:
                names = enumeration._member_names_
                values = [m.value for m in enumeration]
                missing_names = []
                missing_value = 0
                for name, alias in enumeration._member_map_.items():
                    if name in names or alias.value < 0:
                        continue
                    missed = [v for v in _iter_bits_lsb(alias.value) if v not in values]
                    if missed:
                        missing_names.append(name)
                        for val in missed:
                            missing_value |= val
                if missing_names:
                    if len(missing_names) == 1:
                        alias = 'alias %s is missing' % missing_names[0]
                    else:
                        alias = 'aliases %s and %s are missing' % (
                            ', '.join(missing_names[:-1]), missing_names[-1])
                    if _is_single_bit(missing_value):
                        value = 'value 0x%x' % missing_value
                    else:
                        value = 'combined values of 0x%x' % missing_value
                    raise ValueError('invalid Flag %r: %s %s [use enum.show_flag_values(value) '
                                     'for details]' % (cls_name, alias, value))
        return enumeration


def global_enum_repr(self):
    return f'{self.__class__.__module__.split(".")[-1]}.{self._name_}'


def global_flag_repr(self):
    module = self.__class__.__module__.split('.')[-1]
    if self._name_ is None:
        return f'{module}.{self.__class__.__name__}({self._value_!r})'
    if _is_single_bit(self._value_):
        return f'{module}.{self._name_}'
    keep = self._boundary_ is FlagBoundary.KEEP
    return '|'.join([name if keep and name[0].isdigit() else f'{module}.{name}'
                     for name in self._name_.split('|')])


def global_str(self):
    if self._name_ is None:
        return f'{self.__class__.__name__}({self._value_!r})'
    return self._name_


def global_enum(cls, update_str=False):
    cls.__repr__ = global_flag_repr if issubclass(cls, Flag) else global_enum_repr
    if not issubclass(cls, ReprEnum) or update_str:
        cls.__str__ = global_str
    module = sys.modules[cls.__module__]
    for name, member in cls.__members__.items():
        setattr(module, name, member)
    return cls
