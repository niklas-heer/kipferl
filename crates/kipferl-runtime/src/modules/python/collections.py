"""Container datatypes.

See https://docs.python.org/3.12/library/collections.html

This is Lib/collections/__init__.py of CPython 3.12 without comments. Copyright (c) 2001-2023
Python Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""


__all__ = [
    'ChainMap',
    'Counter',
    'OrderedDict',
    'UserDict',
    'UserList',
    'UserString',
    'defaultdict',
    'deque',
    'namedtuple',
]

import collections.abc as _collections_abc
import sys as _sys

from keyword import iskeyword as _iskeyword
from operator import itemgetter as _itemgetter
from reprlib import recursive_repr as _recursive_repr

_END = object()


def _place(bound, length):
    if not hasattr(type(bound), "__index__"):
        raise TypeError("slice indices must be integers or have an __index__ method")
    return slice(bound).indices(length)[1]


class deque:
    """A list-like sequence optimized for data accesses near its endpoints."""

    # The items are _kipferl_items[_kipferl_head:]. Slots before _kipferl_head are free and hold None,
    # so both ends grow and shrink in constant time on average.

    def __init__(self, iterable=(), maxlen=None):
        if maxlen is not None:
            if not isinstance(maxlen, int):
                raise TypeError("an integer is required")
            if maxlen < 0:
                raise ValueError("maxlen must be non-negative")
        self._kipferl_maxlen = maxlen
        self._kipferl_head = 0
        self._kipferl_items = []
        self.extend(iterable)

    @property
    def maxlen(self):
        """maximum size of a deque or None if unbounded"""
        return self._kipferl_maxlen

    def _list(self):
        return self._kipferl_items[self._kipferl_head:] if self._kipferl_head else self._kipferl_items

    def _set(self, items):
        self._kipferl_items = items
        self._kipferl_head = 0

    def append(self, item):
        """Add an element to the right side of the deque."""
        self._kipferl_items.append(item)
        if self._kipferl_maxlen is not None and len(self) > self._kipferl_maxlen:
            self.popleft()

    def appendleft(self, item):
        """Add an element to the left side of the deque."""
        if self._kipferl_maxlen is not None and len(self) >= self._kipferl_maxlen:
            if self._kipferl_maxlen == 0:
                return
            self.pop()
        if self._kipferl_head == 0:
            free = len(self._kipferl_items) + 8
            self._kipferl_items = [None] * free + self._kipferl_items
            self._kipferl_head = free
        self._kipferl_head -= 1
        self._kipferl_items[self._kipferl_head] = item

    def extend(self, iterable):
        """Extend the right side of the deque with elements from the iterable"""
        if iterable is self:
            iterable = list(self)
        maxlen = self._kipferl_maxlen
        if maxlen is None:
            self._kipferl_items.extend(iterable)
        else:
            for item in iterable:
                self.append(item)

    def extendleft(self, iterable):
        """Extend the left side of the deque with elements from the iterable"""
        if iterable is self:
            iterable = list(self)
        for item in iterable:
            self.appendleft(item)

    def pop(self):
        """Remove and return the rightmost element."""
        if len(self._kipferl_items) == self._kipferl_head:
            raise IndexError("pop from an empty deque")
        return self._kipferl_items.pop()

    def popleft(self):
        """Remove and return the leftmost element."""
        head = self._kipferl_head
        if len(self._kipferl_items) == head:
            raise IndexError("pop from an empty deque")
        item = self._kipferl_items[head]
        self._kipferl_items[head] = None
        head += 1
        if head > 32 and head * 2 > len(self._kipferl_items):
            self._kipferl_items = self._kipferl_items[head:]
            head = 0
        self._kipferl_head = head
        return item

    def clear(self):
        """Remove all elements from the deque."""
        self._set([])

    def copy(self):
        """Return a shallow copy of a deque."""
        return type(self)(self._list(), self._kipferl_maxlen)

    def __copy__(self):
        return self.copy()

    def __reduce__(self):
        arguments = () if self._kipferl_maxlen is None else ((), self._kipferl_maxlen)
        state = _state_without(self, "_kipferl_items", "_kipferl_head", "_kipferl_maxlen")
        return type(self), arguments, state, iter(self)

    def rotate(self, n=1):
        """Rotate the deque n steps to the right (default n=1).  If n is negative, rotates left."""
        items = self._list()
        if items:
            n = n % len(items)
            if n:
                self._set(items[-n:] + items[:-n])

    def reverse(self):
        """Reverse *IN PLACE*"""
        self._set(self._list()[::-1])

    def count(self, value):
        """Return number of occurrences of value."""
        return self._list().count(value)

    def index(self, value, start=0, stop=_END):
        """Return first index of value. Raises ValueError if the value is not present."""
        items = self._list()
        start = _place(start, len(items))
        stop = len(items) if stop is _END else _place(stop, len(items))
        for position in range(start, stop):
            if items[position] is value or items[position] == value:
                return position
        raise ValueError("%r is not in deque" % (value,))

    def insert(self, index, value):
        """Insert value before index"""
        if self._kipferl_maxlen is not None and len(self) >= self._kipferl_maxlen:
            raise IndexError("deque already at its maximum size")
        items = self._list()
        items.insert(index, value)
        self._set(items)

    def remove(self, value):
        """Remove first occurrence of value."""
        items = self._list()
        if value not in items:
            raise ValueError("%r is not in deque" % (value,))
        items.remove(value)
        self._set(items)

    def __len__(self):
        return len(self._kipferl_items) - self._kipferl_head

    def __bool__(self):
        return len(self._kipferl_items) > self._kipferl_head

    def _position(self, index):
        if not isinstance(index, int):
            raise TypeError("sequence index must be integer, not '%s'"
                            % type(index).__name__)
        size = len(self._kipferl_items) - self._kipferl_head
        if index < 0:
            index += size
        if not 0 <= index < size:
            raise IndexError("deque index out of range")
        return self._kipferl_head + index

    def __getitem__(self, index):
        return self._kipferl_items[self._position(index)]

    def __setitem__(self, index, value):
        self._kipferl_items[self._position(index)] = value

    def __delitem__(self, index):
        del self._kipferl_items[self._position(index)]

    def __contains__(self, value):
        return value in self._list()

    def __iter__(self):
        items = self._kipferl_items
        size = len(self)
        for position in range(size):
            if len(self) != size or items is not self._kipferl_items:
                raise RuntimeError("deque mutated during iteration")
            yield items[self._kipferl_head + position]

    def __reversed__(self):
        return iter(self._list()[::-1])

    @_recursive_repr("[...]")
    def __repr__(self):
        if self._kipferl_maxlen is None:
            return "%s(%r)" % (type(self).__name__, self._list())
        return "%s(%r, maxlen=%d)" % (type(self).__name__, self._list(), self._kipferl_maxlen)

    def __eq__(self, other):
        if not isinstance(other, deque):
            return NotImplemented
        return self._list() == other._list()

    def __lt__(self, other):
        if not isinstance(other, deque):
            return NotImplemented
        return tuple(self._list()) < tuple(other._list())

    def __le__(self, other):
        if not isinstance(other, deque):
            return NotImplemented
        return tuple(self._list()) <= tuple(other._list())

    def __gt__(self, other):
        if not isinstance(other, deque):
            return NotImplemented
        return tuple(self._list()) > tuple(other._list())

    def __ge__(self, other):
        if not isinstance(other, deque):
            return NotImplemented
        return tuple(self._list()) >= tuple(other._list())

    def __add__(self, other):
        if not isinstance(other, deque):
            raise TypeError('can only concatenate deque (not "%s") to deque'
                            % type(other).__name__)
        result = self.copy()
        result.extend(other)
        return result

    def __iadd__(self, other):
        self.extend(other)
        return self

    def __mul__(self, n):
        return type(self)(self._list() * n, self._kipferl_maxlen)

    def __rmul__(self, n):
        return self * n

    def __imul__(self, n):
        items = self._list() * n
        self._set(items if self._kipferl_maxlen is None or len(items) <= self._kipferl_maxlen
                  else items[len(items) - self._kipferl_maxlen:])
        return self


_collections_abc.MutableSequence.register(deque)


class defaultdict(dict):
    """defaultdict(default_factory=None, /, [...]) --> dict with default factory"""

    def __init__(self, default_factory=None, /, *args, **kwargs):
        if default_factory is not None and not callable(default_factory):
            raise TypeError("first argument must be callable or None")
        self.default_factory = default_factory
        super().__init__(*args, **kwargs)

    def __missing__(self, key):
        factory = self.default_factory
        if factory is None:
            raise KeyError(key)
        value = self[key] = factory()
        return value

    def copy(self):
        """D.copy() -> a shallow copy of D."""
        return type(self)(self.default_factory, self)

    def __copy__(self):
        return self.copy()

    def __reduce__(self):
        factory = self.default_factory
        arguments = () if factory is None else (factory,)
        return type(self), arguments, None, None, iter(self.items())

    @_recursive_repr()
    def __repr__(self):
        return "%s(%r, %r)" % (type(self).__name__, self.default_factory, dict(self))

    def __or__(self, other):
        if not isinstance(other, dict):
            return NotImplemented
        result = self.copy()
        result.update(other)
        return result

    def __ror__(self, other):
        if not isinstance(other, dict):
            return NotImplemented
        result = type(self)(self.default_factory, other)
        result.update(self)
        return result


_MISSING = object()


class OrderedDict(dict):
    """Dictionary that remembers insertion order"""

    # A plain dict keeps insertion order here as well; this adds the methods
    # that move entries, and a comparison that respects the order.

    def move_to_end(self, key, last=True):
        """Move an existing element to the end (or beginning if last is false)."""
        if key not in self:
            raise KeyError(key)
        value = dict.pop(self, key)
        if last:
            dict.__setitem__(self, key, value)
        else:
            others = list(dict.items(self))
            dict.clear(self)
            dict.__setitem__(self, key, value)
            dict.update(self, others)

    def popitem(self, last=True):
        """Remove and return a (key, value) pair from the dictionary."""
        if not self:
            raise KeyError("dictionary is empty")
        if last:
            return dict.popitem(self)
        for key in self:
            break
        return key, dict.pop(self, key)

    def pop(self, key, default=_MISSING):
        """Remove the key and return its value, or the default if it is missing."""
        if default is _MISSING:
            return dict.pop(self, key)
        return dict.pop(self, key, default)

    @_recursive_repr()
    def __repr__(self):
        if not self:
            return "%s()" % type(self).__name__
        return "%s(%r)" % (type(self).__name__, dict(self))

    def __reversed__(self):
        return iter(list(self.keys())[::-1])

    def copy(self):
        """od.copy() -> a shallow copy of od"""
        return type(self)(self)

    def __copy__(self):
        return self.copy()

    def __reduce__(self):
        state = self.__getstate__()
        return type(self), (), state, None, iter(self.items())

    @classmethod
    def fromkeys(cls, iterable, value=None):
        """Create a new ordered dictionary with keys from iterable and values set to value."""
        self = cls()
        for key in iterable:
            self[key] = value
        return self

    def __eq__(self, other):
        if isinstance(other, OrderedDict) and list(self.keys()) != list(other.keys()):
            return False
        if not isinstance(other, dict):
            return NotImplemented
        return dict(self) == dict(other)

    def __ne__(self, other):
        return not self == other

    def __or__(self, other):
        if not isinstance(other, dict):
            return NotImplemented
        result = type(self)(self)
        result.update(other)
        return result

    def __ror__(self, other):
        if not isinstance(other, dict):
            return NotImplemented
        result = type(self)(other)
        result.update(self)
        return result


try:
    class _TupleProbe(tuple):
        pass
    _Tuple = tuple
except TypeError:
    class _Tuple:
        # Named tuples hold a tuple while classes cannot extend `tuple` itself.
        def __new__(cls, values=()):
            self = object.__new__(cls)
            self._kipferl_native = tuple(values)
            return self

        def __len__(self):
            return len(self._kipferl_native)

        def __iter__(self):
            return iter(self._kipferl_native)

        def __getitem__(self, index):
            return self._kipferl_native[index]

        def __contains__(self, value):
            return value in self._kipferl_native

        def __hash__(self):
            return hash(self._kipferl_native)

        def __eq__(self, other):
            return self._kipferl_native == _plain(other)

        def __ne__(self, other):
            return self._kipferl_native != _plain(other)

        def __lt__(self, other):
            return self._kipferl_native < _plain(other)

        def __gt__(self, other):
            return _plain(other) < self._kipferl_native

        def __le__(self, other):
            return not _plain(other) < self._kipferl_native

        def __ge__(self, other):
            return not self._kipferl_native < _plain(other)

        def __add__(self, other):
            return tuple(list(self._kipferl_native) + list(_plain(other)))

        def __radd__(self, other):
            return tuple(list(other) + list(self._kipferl_native))

        def __mul__(self, n):
            return tuple(list(self._kipferl_native) * n)

        def index(self, value, start=0, stop=_sys.maxsize, /):
            return self._kipferl_native.index(value, start, stop)

        def count(self, value, /):
            return self._kipferl_native.count(value)

    _kipferl_holds(_Tuple, tuple)

    def _plain(value):
        return value._kipferl_native if isinstance(value, _Tuple) else value


def _state_without(self, *names):
    """The attributes of an object apart from those that hold its content."""
    state = {name: value for name, value in self.__dict__.items() if name not in names}
    return state or None


def _field(index):
    def refuse(self, value):
        raise AttributeError("can't set attribute")
    return property(lambda self: self[index], refuse)


def _check_field_names(typename, field_names, rename):
    if isinstance(field_names, str):
        field_names = field_names.replace(',', ' ').split()
    field_names = [str(name) for name in field_names]
    if rename:
        seen = set()
        for index, name in enumerate(field_names):
            if (not name.isidentifier() or _iskeyword(name)
                    or name.startswith('_') or name in seen):
                field_names[index] = f'_{index}'
            seen.add(name)
    for name in [typename] + field_names:
        if not name.isidentifier():
            raise ValueError('Type names and field names must be valid '
                             f'identifiers: {name!r}')
        if _iskeyword(name):
            raise ValueError('Type names and field names cannot be a '
                             f'keyword: {name!r}')
    seen = set()
    for name in field_names:
        if name.startswith('_') and not rename:
            raise ValueError('Field names cannot start with an underscore: '
                             f'{name!r}')
        if name in seen:
            raise ValueError(f'Encountered duplicate field name: {name!r}')
        seen.add(name)
    return field_names


_NAMEDTUPLE = """
class {name}(_Tuple):
    __slots__ = ()
    _fields = _names
    _field_defaults = _defaults
    __match_args__ = _names

    def __new__(_cls{arguments}):
        return _Tuple.__new__(_cls, ({values}))

    @classmethod
    def _make(cls, iterable):
        values = tuple(iterable)
        if len(values) != {count}:
            raise TypeError(f'Expected {count} arguments, got {{len(values)}}')
        return _Tuple.__new__(cls, values)

    def _replace(self, /, **kwds):
        values = [kwds.pop(name, value) for name, value in zip(self._fields, self)]
        if kwds:
            raise ValueError(f'Got unexpected field names: {{list(kwds)!r}}')
        return self._make(values)

    def _asdict(self):
        return dict(zip(self._fields, self))

    def __getnewargs__(self):
        return tuple(self)

    def __repr__(self):
        fields = [name + '=' + repr(value) for name, value in zip(self._fields, self)]
        return type(self).__name__ + '(' + ', '.join(fields) + ')'
"""


def namedtuple(typename, field_names, *, rename=False, defaults=None, module=None):
    """Returns a new subclass of tuple with named fields."""
    typename = str(typename)
    names = _check_field_names(typename, field_names, rename)
    values = [] if defaults is None else list(defaults)
    if len(values) > len(names):
        raise TypeError('Got more default values than field names')
    first = len(names) - len(values)
    arguments = "".join([
        ", " + name if index < first else f", {name}=_values[{index - first}]"
        for index, name in enumerate(names)])
    scope = {
        "_Tuple": _Tuple,
        "_names": tuple(names),
        "_defaults": dict(zip(names[first:], values)),
        "_values": values,
        "__name__": module or "__main__",
    }
    exec(_NAMEDTUPLE.format(name=typename, arguments=arguments, count=len(names),
                            values="".join([name + ", " for name in names])), scope)
    result = scope[typename]
    result.__doc__ = f"{typename}({', '.join(names)})"
    for index, name in enumerate(names):
        setattr(result, name, _field(index))
    if module is None:
        try:
            module = _sys._getframe(1).f_globals.get("__name__", "__main__")
        except (AttributeError, ValueError):
            module = "__main__"
    result.__module__ = module
    return result


def _count_elements(mapping, iterable):
    mapping_get = mapping.get
    for elem in iterable:
        mapping[elem] = mapping_get(elem, 0) + 1

class Counter(dict):

    def __init__(self, iterable=None, /, **kwds):
        super().__init__()
        self.update(iterable, **kwds)

    def __missing__(self, key):
        return 0

    def total(self):
        return sum(self.values())

    def _ranked(self):
        # Equal counts keep their order, which reverse=True does not do here yet.
        entries = list(self.items())[::-1]
        entries.sort(key=_itemgetter(1))
        return entries[::-1]

    def most_common(self, n=None):
        if n is None:
            return self._ranked()

        return self._ranked()[:max(n, 0)]

    def elements(self):
        for elem, count in self.items():
            for _ in range(count):
                yield elem

    @classmethod
    def fromkeys(cls, iterable, v=None):
        raise NotImplementedError(
            'Counter.fromkeys() is undefined.  Use Counter(iterable) instead.')

    def update(self, iterable=None, /, **kwds):

        if iterable is not None:
            if isinstance(iterable, _collections_abc.Mapping):
                if self:
                    self_get = self.get
                    for elem, count in iterable.items():
                        self[elem] = count + self_get(elem, 0)
                else:
                    super().update(iterable)
            else:
                _count_elements(self, iterable)
        if kwds:
            self.update(kwds)

    def subtract(self, iterable=None, /, **kwds):
        if iterable is not None:
            self_get = self.get
            if isinstance(iterable, _collections_abc.Mapping):
                for elem, count in iterable.items():
                    self[elem] = self_get(elem, 0) - count
            else:
                for elem in iterable:
                    self[elem] = self_get(elem, 0) - 1
        if kwds:
            self.subtract(kwds)

    def copy(self):
        return type(self)(self)

    def __reduce__(self):
        return type(self), (dict(self),)

    def __delitem__(self, elem):
        if elem in self:
            super().__delitem__(elem)

    def __repr__(self):
        if not self:
            return f'{type(self).__name__}()'
        try:
            d = dict(self.most_common())
        except TypeError:
            d = dict(self)
        return f'{type(self).__name__}({d!r})'

    def __eq__(self, other):
        if not isinstance(other, Counter):
            return dict(self) == other if isinstance(other, dict) else NotImplemented
        return all([self[e] == other[e] for c in (self, other) for e in c])

    def __ne__(self, other):
        return not self == other

    def __le__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        return all([self[e] <= other[e] for c in (self, other) for e in c])

    def __lt__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        return self <= other and self != other

    def __ge__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        return all([self[e] >= other[e] for c in (self, other) for e in c])

    def __gt__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        return self >= other and self != other

    def __add__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            newcount = count + other[elem]
            if newcount > 0:
                result[elem] = newcount
        for elem, count in other.items():
            if elem not in self and count > 0:
                result[elem] = count
        return result

    def __sub__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            newcount = count - other[elem]
            if newcount > 0:
                result[elem] = newcount
        for elem, count in other.items():
            if elem not in self and count < 0:
                result[elem] = 0 - count
        return result

    def __or__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            other_count = other[elem]
            newcount = other_count if count < other_count else count
            if newcount > 0:
                result[elem] = newcount
        for elem, count in other.items():
            if elem not in self and count > 0:
                result[elem] = count
        return result

    def __and__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            other_count = other[elem]
            newcount = count if count < other_count else other_count
            if newcount > 0:
                result[elem] = newcount
        return result

    def __pos__(self):
        result = Counter()
        for elem, count in self.items():
            if count > 0:
                result[elem] = count
        return result

    def __neg__(self):
        result = Counter()
        for elem, count in self.items():
            if count < 0:
                result[elem] = 0 - count
        return result

    def _keep_positive(self):
        nonpositive = [elem for elem, count in self.items() if not count > 0]
        for elem in nonpositive:
            del self[elem]
        return self

    def __iadd__(self, other):
        for elem, count in other.items():
            self[elem] += count
        return self._keep_positive()

    def __isub__(self, other):
        for elem, count in other.items():
            self[elem] -= count
        return self._keep_positive()

    def __ior__(self, other):
        for elem, other_count in other.items():
            count = self[elem]
            if other_count > count:
                self[elem] = other_count
        return self._keep_positive()

    def __iand__(self, other):
        for elem, count in self.items():
            other_count = other[elem]
            if other_count < count:
                self[elem] = other_count
        return self._keep_positive()

class ChainMap(_collections_abc.MutableMapping):

    def __init__(self, *maps):
        self.maps = list(maps) or [{}]

    def __missing__(self, key):
        raise KeyError(key)

    def __getitem__(self, key):
        for mapping in self.maps:
            try:
                return mapping[key]
            except KeyError:
                pass
        return self.__missing__(key)

    def get(self, key, default=None):
        return self[key] if key in self else default

    def __len__(self):
        return len(self._order())

    def __iter__(self):
        return iter(self._order())

    def _order(self):
        d = {}
        for mapping in self.maps[::-1]:
            for key in mapping:
                d[key] = None
        return d

    def __contains__(self, key):
        return any([key in m for m in self.maps])

    def __bool__(self):
        return any(self.maps)

    @_recursive_repr()
    def __repr__(self):
        return f'{type(self).__name__}({", ".join([repr(m) for m in self.maps])})'

    @classmethod
    def fromkeys(cls, iterable, *args):
        return cls(dict.fromkeys(iterable, *args))

    def copy(self):
        return type(self)(self.maps[0].copy(), *self.maps[1:])

    def __copy__(self):
        return self.copy()

    def new_child(self, m=None, **kwargs):
        if m is None:
            m = kwargs
        elif kwargs:
            m.update(kwargs)
        return type(self)(m, *self.maps)

    @property
    def parents(self):
        return type(self)(*self.maps[1:])

    def __setitem__(self, key, value):
        self.maps[0][key] = value

    def __delitem__(self, key):
        try:
            del self.maps[0][key]
        except KeyError:
            raise KeyError(f'Key not found in the first mapping: {key!r}')

    def popitem(self):
        try:
            return self.maps[0].popitem()
        except KeyError:
            raise KeyError('No keys found in the first mapping.')

    def pop(self, key, *args):
        try:
            return self.maps[0].pop(key, *args)
        except KeyError:
            raise KeyError(f'Key not found in the first mapping: {key!r}')

    def clear(self):
        self.maps[0].clear()

    def __ior__(self, other):
        self.maps[0].update(other)
        return self

    def __or__(self, other):
        if not isinstance(other, _collections_abc.Mapping):
            return NotImplemented
        m = self.copy()
        m.maps[0].update(other)
        return m

    def __ror__(self, other):
        if not isinstance(other, _collections_abc.Mapping):
            return NotImplemented
        m = dict(other)
        for child in self.maps[::-1]:
            m.update(child)
        return type(self)(m)

class UserDict(_collections_abc.MutableMapping):

    def __init__(self, dict=None, /, **kwargs):
        self.data = {}
        if dict is not None:
            self.update(dict)
        if kwargs:
            self.update(kwargs)

    def __len__(self):
        return len(self.data)

    def __getitem__(self, key):
        if key in self.data:
            return self.data[key]
        if hasattr(type(self), "__missing__"):
            return type(self).__missing__(self, key)
        raise KeyError(key)

    def __setitem__(self, key, item):
        self.data[key] = item

    def __delitem__(self, key):
        del self.data[key]

    def __iter__(self):
        return iter(self.data)

    def __contains__(self, key):
        return key in self.data

    def get(self, key, default=None):
        if key in self:
            return self[key]
        return default

    def __repr__(self):
        return repr(self.data)

    def __or__(self, other):
        if isinstance(other, UserDict):
            return type(self)(self.data | other.data)
        if isinstance(other, dict):
            return type(self)(self.data | other)
        return NotImplemented

    def __ror__(self, other):
        if isinstance(other, UserDict):
            return type(self)(other.data | self.data)
        if isinstance(other, dict):
            return type(self)(other | self.data)
        return NotImplemented

    def __ior__(self, other):
        if isinstance(other, UserDict):
            self.data |= other.data
        else:
            self.data |= other
        return self

    def __copy__(self):
        inst = type(self).__new__(type(self))
        inst.__dict__.update(self.__dict__)
        inst.__dict__["data"] = self.__dict__["data"].copy()
        return inst

    def copy(self):
        if type(self) is UserDict:
            return UserDict(self.data.copy())
        import copy
        data = self.data
        try:
            self.data = {}
            c = copy.copy(self)
        finally:
            self.data = data
        c.update(self)
        return c

    @classmethod
    def fromkeys(cls, iterable, value=None):
        d = cls()
        for key in iterable:
            d[key] = value
        return d

class UserList(_collections_abc.MutableSequence):

    def __init__(self, initlist=None):
        self.data = []
        if initlist is not None:
            if type(initlist) == type(self.data):
                self.data = initlist[:]
            elif isinstance(initlist, UserList):
                self.data = initlist.data[:]
            else:
                self.data = list(initlist)

    def __repr__(self):
        return repr(self.data)

    def __lt__(self, other):
        return self.data < self._cast(other)

    def __le__(self, other):
        return self.data <= self._cast(other)

    def __eq__(self, other):
        return self.data == self._cast(other)

    def __gt__(self, other):
        return self.data > self._cast(other)

    def __ge__(self, other):
        return self.data >= self._cast(other)

    def _cast(self, other):
        return other.data if isinstance(other, UserList) else other

    def __contains__(self, item):
        return item in self.data

    def __len__(self):
        return len(self.data)

    def __getitem__(self, i):
        if isinstance(i, slice):
            return type(self)(self.data[i])
        else:
            return self.data[i]

    def __setitem__(self, i, item):
        self.data[i] = item

    def __delitem__(self, i):
        del self.data[i]

    def __add__(self, other):
        if isinstance(other, UserList):
            return type(self)(self.data + other.data)
        elif isinstance(other, type(self.data)):
            return type(self)(self.data + other)
        return type(self)(self.data + list(other))

    def __radd__(self, other):
        if isinstance(other, UserList):
            return type(self)(other.data + self.data)
        elif isinstance(other, type(self.data)):
            return type(self)(other + self.data)
        return type(self)(list(other) + self.data)

    def __iadd__(self, other):
        if isinstance(other, UserList):
            self.data += other.data
        elif isinstance(other, type(self.data)):
            self.data += other
        else:
            self.data += list(other)
        return self

    def __mul__(self, n):
        return type(self)(self.data * n)

    __rmul__ = __mul__

    def __imul__(self, n):
        self.data *= n
        return self

    def __copy__(self):
        inst = type(self).__new__(type(self))
        inst.__dict__.update(self.__dict__)
        inst.__dict__["data"] = self.__dict__["data"][:]
        return inst

    def append(self, item):
        self.data.append(item)

    def insert(self, i, item):
        self.data.insert(i, item)

    def pop(self, i=-1):
        return self.data.pop(i)

    def remove(self, item):
        self.data.remove(item)

    def clear(self):
        self.data.clear()

    def copy(self):
        return type(self)(self)

    def count(self, item):
        return self.data.count(item)

    def index(self, item, *args):
        return self.data.index(item, *args)

    def reverse(self):
        self.data.reverse()

    def sort(self, /, *args, **kwds):
        self.data.sort(*args, **kwds)

    def extend(self, other):
        if isinstance(other, UserList):
            self.data.extend(other.data)
        else:
            self.data.extend(other)

class UserString(_collections_abc.Sequence):

    def __init__(self, seq):
        if isinstance(seq, str):
            self.data = seq
        elif isinstance(seq, UserString):
            self.data = seq.data[:]
        else:
            self.data = str(seq)

    def __str__(self):
        return str(self.data)

    def __repr__(self):
        return repr(self.data)

    def __int__(self):
        return int(self.data)

    def __float__(self):
        return float(self.data)

    def __complex__(self):
        return complex(self.data)

    def __hash__(self):
        return hash(self.data)

    def __getnewargs__(self):
        return (self.data[:],)

    def __eq__(self, string):
        if isinstance(string, UserString):
            return self.data == string.data
        return self.data == string

    def __lt__(self, string):
        if isinstance(string, UserString):
            return self.data < string.data
        return self.data < string

    def __le__(self, string):
        if isinstance(string, UserString):
            return self.data <= string.data
        return self.data <= string

    def __gt__(self, string):
        if isinstance(string, UserString):
            return self.data > string.data
        return self.data > string

    def __ge__(self, string):
        if isinstance(string, UserString):
            return self.data >= string.data
        return self.data >= string

    def __contains__(self, char):
        if isinstance(char, UserString):
            char = char.data
        return char in self.data

    def __len__(self):
        return len(self.data)

    def __getitem__(self, index):
        return type(self)(self.data[index])

    def __add__(self, other):
        if isinstance(other, UserString):
            return type(self)(self.data + other.data)
        elif isinstance(other, str):
            return type(self)(self.data + other)
        return type(self)(self.data + str(other))

    def __radd__(self, other):
        if isinstance(other, str):
            return type(self)(other + self.data)
        return type(self)(str(other) + self.data)

    def __mul__(self, n):
        return type(self)(self.data * n)

    __rmul__ = __mul__

    def __mod__(self, args):
        return type(self)(self.data % args)

    def __rmod__(self, template):
        return type(self)(str(template) % self)

    def capitalize(self):
        return type(self)(self.data.capitalize())

    def casefold(self):
        return type(self)(self.data.casefold())

    def center(self, width, *args):
        return type(self)(self.data.center(width, *args))

    def count(self, sub, start=0, end=_sys.maxsize):
        if isinstance(sub, UserString):
            sub = sub.data
        return self.data.count(sub, start, end)

    def removeprefix(self, prefix, /):
        if isinstance(prefix, UserString):
            prefix = prefix.data
        return type(self)(self.data.removeprefix(prefix))

    def removesuffix(self, suffix, /):
        if isinstance(suffix, UserString):
            suffix = suffix.data
        return type(self)(self.data.removesuffix(suffix))

    def encode(self, encoding='utf-8', errors='strict'):
        encoding = 'utf-8' if encoding is None else encoding
        errors = 'strict' if errors is None else errors
        return self.data.encode(encoding, errors)

    def endswith(self, suffix, start=0, end=_sys.maxsize):
        return self.data.endswith(suffix, start, end)

    def expandtabs(self, tabsize=8):
        return type(self)(self.data.expandtabs(tabsize))

    def find(self, sub, start=0, end=_sys.maxsize):
        if isinstance(sub, UserString):
            sub = sub.data
        return self.data.find(sub, start, end)

    def format(self, /, *args, **kwds):
        return self.data.format(*args, **kwds)

    def format_map(self, mapping):
        return self.data.format_map(mapping)

    def index(self, sub, start=0, end=_sys.maxsize):
        return self.data.index(sub, start, end)

    def isalpha(self):
        return self.data.isalpha()

    def isalnum(self):
        return self.data.isalnum()

    def isascii(self):
        return self.data.isascii()

    def isdecimal(self):
        return self.data.isdecimal()

    def isdigit(self):
        return self.data.isdigit()

    def isidentifier(self):
        return self.data.isidentifier()

    def islower(self):
        return self.data.islower()

    def isnumeric(self):
        return self.data.isnumeric()

    def isprintable(self):
        return self.data.isprintable()

    def isspace(self):
        return self.data.isspace()

    def istitle(self):
        return self.data.istitle()

    def isupper(self):
        return self.data.isupper()

    def join(self, seq):
        return self.data.join(seq)

    def ljust(self, width, *args):
        return type(self)(self.data.ljust(width, *args))

    def lower(self):
        return type(self)(self.data.lower())

    def lstrip(self, chars=None):
        return type(self)(self.data.lstrip(chars))

    @staticmethod
    def maketrans(*args):
        return str.maketrans(*args)

    def partition(self, sep):
        return self.data.partition(sep)

    def replace(self, old, new, maxsplit=-1):
        if isinstance(old, UserString):
            old = old.data
        if isinstance(new, UserString):
            new = new.data
        return type(self)(self.data.replace(old, new, maxsplit))

    def rfind(self, sub, start=0, end=_sys.maxsize):
        if isinstance(sub, UserString):
            sub = sub.data
        return self.data.rfind(sub, start, end)

    def rindex(self, sub, start=0, end=_sys.maxsize):
        return self.data.rindex(sub, start, end)

    def rjust(self, width, *args):
        return type(self)(self.data.rjust(width, *args))

    def rpartition(self, sep):
        return self.data.rpartition(sep)

    def rstrip(self, chars=None):
        return type(self)(self.data.rstrip(chars))

    def split(self, sep=None, maxsplit=-1):
        return self.data.split(sep, maxsplit)

    def rsplit(self, sep=None, maxsplit=-1):
        return self.data.rsplit(sep, maxsplit)

    def splitlines(self, keepends=False):
        return self.data.splitlines(keepends)

    def startswith(self, prefix, start=0, end=_sys.maxsize):
        return self.data.startswith(prefix, start, end)

    def strip(self, chars=None):
        return type(self)(self.data.strip(chars))

    def swapcase(self):
        return type(self)(self.data.swapcase())

    def title(self):
        return type(self)(self.data.title())

    def translate(self, *args):
        return type(self)(self.data.translate(*args))

    def upper(self):
        return type(self)(self.data.upper())

    def zfill(self, width):
        return type(self)(self.data.zfill(width))
