"""Higher-order functions.

See https://docs.python.org/3.12/library/functools.html

This is Lib/functools.py of CPython 3.12 without comments. Copyright (c) 2001-2023
Python Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""


__all__ = ['update_wrapper', 'wraps', 'WRAPPER_ASSIGNMENTS', 'WRAPPER_UPDATES',
           'total_ordering', 'cache', 'cmp_to_key', 'lru_cache', 'reduce',
           'partial', 'partialmethod', 'singledispatch', 'singledispatchmethod',
           'cached_property']

from collections import namedtuple

WRAPPER_ASSIGNMENTS = ('__module__', '__name__', '__qualname__', '__doc__',
                       '__annotations__', '__type_params__')
WRAPPER_UPDATES = ('__dict__',)


def _items_of(namespace):
    return list(namespace.items())


def update_wrapper(wrapper, wrapped, assigned=None, updated=None):
    """Update a wrapper function to look like the wrapped function"""
    for attr in WRAPPER_ASSIGNMENTS if assigned is None else assigned:
        try:
            value = getattr(wrapped, attr)
        except AttributeError:
            continue
        try:
            setattr(wrapper, attr, value)
        except (AttributeError, TypeError):
            # The engine does not let functions change all of these.
            pass
    for attr in WRAPPER_UPDATES if updated is None else updated:
        for name, value in _items_of(getattr(wrapped, attr, {})):
            setattr(wrapper, name, value)
    wrapper.__wrapped__ = wrapped
    return wrapper


def wraps(wrapped, assigned=None, updated=None):
    """Decorator factory to apply update_wrapper() to a wrapper function"""
    def decorate(wrapper):
        return update_wrapper(wrapper, wrapped, assigned, updated)
    return decorate


def _gt_from_lt(self, other):
    """Return a > b.  Computed by @total_ordering from (not a < b) and (a != b)."""
    op_result = type(self).__lt__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result and self != other


def _le_from_lt(self, other):
    """Return a <= b.  Computed by @total_ordering from (a < b) or (a == b)."""
    op_result = type(self).__lt__(self, other)
    if op_result is NotImplemented:
        return op_result
    return op_result or self == other


def _ge_from_lt(self, other):
    """Return a >= b.  Computed by @total_ordering from (not a < b)."""
    op_result = type(self).__lt__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result


def _ge_from_le(self, other):
    """Return a >= b.  Computed by @total_ordering from (not a <= b) or (a == b)."""
    op_result = type(self).__le__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result or self == other


def _lt_from_le(self, other):
    """Return a < b.  Computed by @total_ordering from (a <= b) and (a != b)."""
    op_result = type(self).__le__(self, other)
    if op_result is NotImplemented:
        return op_result
    return op_result and self != other


def _gt_from_le(self, other):
    """Return a > b.  Computed by @total_ordering from (not a <= b)."""
    op_result = type(self).__le__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result


def _lt_from_gt(self, other):
    """Return a < b.  Computed by @total_ordering from (not a > b) and (a != b)."""
    op_result = type(self).__gt__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result and self != other


def _ge_from_gt(self, other):
    """Return a >= b.  Computed by @total_ordering from (a > b) or (a == b)."""
    op_result = type(self).__gt__(self, other)
    if op_result is NotImplemented:
        return op_result
    return op_result or self == other


def _le_from_gt(self, other):
    """Return a <= b.  Computed by @total_ordering from (not a > b)."""
    op_result = type(self).__gt__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result


def _le_from_ge(self, other):
    """Return a <= b.  Computed by @total_ordering from (not a >= b) or (a == b)."""
    op_result = type(self).__ge__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result or self == other


def _gt_from_ge(self, other):
    """Return a > b.  Computed by @total_ordering from (a >= b) and (a != b)."""
    op_result = type(self).__ge__(self, other)
    if op_result is NotImplemented:
        return op_result
    return op_result and self != other


def _lt_from_ge(self, other):
    """Return a < b.  Computed by @total_ordering from (not a >= b)."""
    op_result = type(self).__ge__(self, other)
    if op_result is NotImplemented:
        return op_result
    return not op_result


_convert = (
    ('__lt__', (('__gt__', _gt_from_lt), ('__le__', _le_from_lt), ('__ge__', _ge_from_lt))),
    ('__le__', (('__ge__', _ge_from_le), ('__lt__', _lt_from_le), ('__gt__', _gt_from_le))),
    ('__gt__', (('__lt__', _lt_from_gt), ('__ge__', _ge_from_gt), ('__le__', _le_from_gt))),
    ('__ge__', (('__le__', _le_from_ge), ('__gt__', _gt_from_ge), ('__lt__', _lt_from_ge))),
)


def _defines(cls, name):
    while cls is not None and cls is not object:
        if name in cls.__dict__:
            return True
        cls = cls.__base__
    return False


def total_ordering(cls):
    """Class decorator that fills in missing ordering methods"""
    for root, others in _convert:
        if _defines(cls, root):
            for name, function in others:
                if not _defines(cls, name):
                    setattr(cls, name, function)
            return cls
    raise ValueError('must define at least one ordering operation: < > <= >=')


class _KeyObject:
    __slots__ = ('obj', '_compare')
    __hash__ = None

    def __init__(self, obj, compare):
        self.obj = obj
        self._compare = compare

    def __lt__(self, other):
        return self._compare(self.obj, other.obj) < 0

    def __gt__(self, other):
        return self._compare(self.obj, other.obj) > 0

    def __eq__(self, other):
        return self._compare(self.obj, other.obj) == 0

    def __le__(self, other):
        return self._compare(self.obj, other.obj) <= 0

    def __ge__(self, other):
        return self._compare(self.obj, other.obj) >= 0


def cmp_to_key(mycmp):
    """Convert a cmp= function into a key= function."""
    def key(obj):
        return _KeyObject(obj, mycmp)
    return key


def reduce(function, iterable, initial=..., /):
    """Apply a function of two arguments cumulatively to the items of an iterable, from left to right."""
    for value in iterable:
        initial = value if initial is ... else function(initial, value)
    if initial is ...:
        raise TypeError("reduce() of empty iterable with no initial value")
    return initial


class partial:
    """New function with partial application of the given arguments and keywords."""

    def __new__(cls, func=..., /, *args, **keywords):
        if func is ...:
            raise TypeError("type 'partial' takes at least one argument")
        if not callable(func):
            raise TypeError("the first argument must be callable")
        if isinstance(func, partial):
            args = tuple(list(func.args) + list(args))
            merged = dict(func.keywords)
            merged.update(keywords)
            keywords = merged
            func = func.func
        self = object.__new__(cls)
        self.func = func
        self.args = args
        self.keywords = keywords
        return self

    def __call__(self, /, *args, **keywords):
        if keywords:
            merged = dict(self.keywords)
            merged.update(keywords)
            return self.func(*self.args, *args, **merged)
        return self.func(*self.args, *args, **self.keywords)

    def __repr__(self):
        parts = [repr(self.func)]
        parts.extend([repr(value) for value in self.args])
        parts.extend([f"{name}={value!r}" for name, value in self.keywords.items()])
        name = type(self).__name__
        if type(self) is partial:
            name = "functools.partial"
        return f"{name}({', '.join(parts)})"

    def __reduce__(self):
        names = dict(self.__dict__)
        for name in ("func", "args", "keywords"):
            del names[name]
        return type(self), (self.func,), (self.func, self.args, self.keywords or None, names or None)

    def __setstate__(self, state):
        if not isinstance(state, tuple):
            raise TypeError("invalid partial state")
        if len(state) != 4:
            raise TypeError(f"expected 4 items in state, got {len(state)}")
        func, args, keywords, names = state
        if (not callable(func) or not isinstance(args, tuple) or
                not (keywords is None or isinstance(keywords, dict)) or
                not (names is None or isinstance(names, dict))):
            raise TypeError("invalid partial state")
        for name, value in (names or {}).items():
            setattr(self, name, value)
        self.func = func
        self.args = args
        self.keywords = {} if keywords is None else dict(keywords)


def partialmethod(func, /, *args, **keywords):
    """Method descriptor with partial application of the given arguments and keywords."""
    if not callable(func):
        raise TypeError(f"{func!r} is not callable or a descriptor")

    def method(self, /, *more, **others):
        merged = dict(keywords)
        merged.update(others)
        return func(self, *args, *more, **merged)
    return method


_CacheInfo = namedtuple("CacheInfo", ["hits", "misses", "maxsize", "currsize"])


def _make_key(args, kwds, typed):
    # One plain argument is its own key, as in CPython.
    if not kwds and not typed and len(args) == 1:
        kind = type(args[0])
        if kind is int or kind is str:
            return args[0]
    key = list(args)
    if kwds:
        key.append(_CacheInfo)
        for item in kwds.items():
            key.append(item)
    if typed:
        key.extend([type(value) for value in args])
        key.extend([type(value) for value in kwds.values()])
    return tuple(key)


def lru_cache(maxsize=128, typed=False):
    """Least-recently-used cache decorator."""
    if isinstance(maxsize, int):
        maxsize = max(maxsize, 0)
    elif callable(maxsize) and isinstance(typed, bool):
        user_function, maxsize = maxsize, 128
        return _cached(user_function, maxsize, typed)
    elif maxsize is not None:
        raise TypeError('Expected first argument to be an integer, a callable, or None')

    def decorating_function(user_function):
        return _cached(user_function, maxsize, typed)
    return decorating_function


def _cached(user_function, maxsize, typed):
    cache = {}
    counts = [0, 0]

    def wrapper(*args, **kwds):
        key = _make_key(args, kwds, typed)
        if key in cache:
            counts[0] += 1
            if maxsize is None:
                return cache[key]
            # The dictionary is ordered by last use.
            result = cache.pop(key)
            cache[key] = result
            return result
        counts[1] += 1
        result = user_function(*args, **kwds)
        if maxsize != 0:
            if maxsize is not None and len(cache) >= maxsize and key not in cache:
                for oldest in cache:
                    break
                del cache[oldest]
            cache[key] = result
        return result

    def cache_info():
        """Report cache statistics"""
        return _CacheInfo(counts[0], counts[1], maxsize, len(cache))

    def cache_clear():
        """Clear the cache and cache statistics"""
        cache.clear()
        counts[0] = counts[1] = 0

    def cache_parameters():
        return {'maxsize': maxsize, 'typed': typed}

    update_wrapper(wrapper, user_function)
    wrapper.cache_info = cache_info
    wrapper.cache_clear = cache_clear
    wrapper.cache_parameters = cache_parameters
    return wrapper


def cache(user_function, /):
    """Simple lightweight unbounded cache.  Sometimes called "memoize"."""
    return _cached(user_function, None, False)


def _class_for_annotation(func):
    annotations = getattr(func, '__annotations__', {})
    for name in annotations:
        if name != 'return':
            cls = annotations[name]
            break
    else:
        raise TypeError(
            f"Invalid first argument to `register()`: {func!r}. "
            f"Use either `@register(some_class)` or plain `@register` "
            f"on an annotated function.")
    if isinstance(cls, str):
        import sys
        cls = eval(cls, dict(_items_of(sys.modules[func.__module__].__dict__)))
    return name, cls


def _classes_of(cls):
    if isinstance(cls, type):
        return [cls]
    members = getattr(cls, '__args__', None)
    if members and all([isinstance(member, type) for member in members]):
        return list(members)
    return None


def singledispatch(func):
    """Single-dispatch generic function decorator."""
    registry = {object: func}
    dispatch_cache = {}

    def dispatch(cls):
        """Runs the dispatch algorithm to return the best available implementation"""
        if cls in dispatch_cache:
            return dispatch_cache[cls]
        found = None
        base = cls
        while base is not None and found is None:
            if base is object:
                # A registered abstract class is closer than object.
                for candidate in registry:
                    if candidate is not object and issubclass(cls, candidate):
                        if found is None or issubclass(candidate, found):
                            found = candidate
            if found is None and base in registry:
                found = base
            base = base.__base__
        dispatch_cache[cls] = registry[found]
        return registry[found]

    def register(cls, func=None):
        """Registers a new implementation for the given *cls* on a *generic_function*."""
        classes = _classes_of(cls)
        if classes is None:
            if func is not None:
                raise TypeError(
                    f"Invalid first argument to `register()`. "
                    f"{cls!r} is not a class or union type.")
            func = cls
            name, cls = _class_for_annotation(func)
            classes = _classes_of(cls)
            if classes is None:
                raise TypeError(f"Invalid annotation for {name!r}. "
                                f"{cls!r} is not a class.")
        elif func is None:
            def decorate(function):
                return register(cls, function)
            return decorate
        for member in classes:
            registry[member] = func
        dispatch_cache.clear()
        return func

    funcname = getattr(func, '__name__', 'singledispatch function')

    def wrapper(*args, **kw):
        if not args:
            raise TypeError(f'{funcname} requires at least 1 positional argument')
        return dispatch(type(args[0]))(*args, **kw)

    update_wrapper(wrapper, func)
    wrapper.register = register
    wrapper.dispatch = dispatch
    wrapper.registry = registry
    wrapper._clear_cache = dispatch_cache.clear
    return wrapper


def singledispatchmethod(func):
    """Single-dispatch generic method descriptor."""
    dispatcher = singledispatch(func)

    def method(self, *args, **kwargs):
        if not args:
            raise TypeError(f'{getattr(func, "__name__", "singledispatchmethod method")} '
                            'requires at least 1 positional argument')
        return dispatcher.dispatch(type(args[0]))(self, *args, **kwargs)

    update_wrapper(method, func)
    method.register = dispatcher.register
    return method


_NOT_FOUND = object()


class cached_property:
    """A property whose value is computed once per instance and then kept in its __dict__."""

    def __init__(self, func):
        self.func = func
        self.attrname = None
        self.__doc__ = getattr(func, "__doc__", None)

    def __set_name__(self, owner, name):
        if self.attrname is None:
            self.attrname = name
        elif name != self.attrname:
            raise TypeError(
                "Cannot assign the same cached_property to two different names "
                f"({self.attrname!r} and {name!r}).")

    def __get__(self, instance, owner=None):
        if instance is None:
            return self
        if self.attrname is None:
            raise TypeError(
                "Cannot use cached_property instance without calling __set_name__ on it.")
        try:
            cache = instance.__dict__
        except AttributeError:
            raise TypeError(
                f"No '__dict__' attribute on {type(instance).__name__!r} "
                f"instance to cache {self.attrname!r} property.") from None
        value = cache.get(self.attrname, _NOT_FOUND)
        if value is _NOT_FOUND:
            value = cache[self.attrname] = self.func(instance)
        return value
