"""Helper to provide extensibility for pickle.

See https://docs.python.org/3.12/library/copyreg.html

Adapted from Lib/copyreg.py of CPython 3.12. Copyright (c) 2001-2023 Python
Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""

__all__ = ["pickle", "constructor",
           "add_extension", "remove_extension", "clear_extension_cache"]

dispatch_table = {}

def pickle(ob_type, pickle_function, constructor_ob=None):
    if not callable(pickle_function):
        raise TypeError("reduction functions must be callable")
    dispatch_table[ob_type] = pickle_function

    # The constructor_ob function is a vestige of safe for unpickling.
    # There is no reason for the caller to pass it anymore.
    if constructor_ob is not None:
        constructor(constructor_ob)

def constructor(object):
    if not callable(object):
        raise TypeError("constructors must be callable")

# Example: provide pickling support for complex numbers.

def pickle_complex(c):
    return complex, (c.real, c.imag)

pickle(complex, pickle_complex, complex)

def pickle_union(obj):
    import functools, operator
    return functools.reduce, (operator.or_, obj.__args__)

# Support for pickling new-style objects

def _reconstructor(cls, base, state):
    if base is object:
        obj = object.__new__(cls)
    elif base is tuple and _kipferl_held_type(cls) is tuple:
        # The engine cannot subclass tuple; named tuples stand in for it.
        from collections import _Tuple
        if issubclass(cls, _Tuple):
            obj = _Tuple.__new__(cls, state)
        else:
            obj = cls.__new__(cls, *state)
    else:
        obj = base.__new__(cls, state)
        if base is dict:
            dict.update(obj, state)
        elif getattr(base, "__init__", None) not in (None, object.__init__):
            base.__init__(obj, state)
    return obj

# Python code for object.__reduce_ex__ for protocols 0 and 1. Of the types in C
# that a class can have as a base, only dict comes here.

def _reduce_ex(self, proto):
    assert proto < 2
    cls = self.__class__
    if issubclass(type(self), dict):
        args = (cls, dict, dict(self))
    elif _kipferl_held_type(cls) is tuple:
        args = (cls, tuple, tuple(self))
    else:
        args = (cls, object, None)
    getstate = self.__getstate__
    if (type(self).__getstate__ is object.__getstate__ and
        getattr(self, "__slots__", None)):
        raise TypeError("a class that defines __slots__ without "
                        "defining __getstate__ cannot be pickled")
    state = getstate()
    if state:
        return _reconstructor, args, state
    else:
        return _reconstructor, args

# Helper for __reduce_ex__ protocol 2

def __newobj__(cls, *args):
    return cls.__new__(cls, *args)

def __newobj_ex__(cls, args, kwargs):
    """Used by pickle protocol 4, instead of __newobj__ to allow classes with
    keyword-only arguments to be pickled correctly.
    """
    return cls.__new__(cls, *args, **kwargs)

def _new_with_names(cls, args, kwargs):
    # What the protocols without an instruction for keyword arguments write.
    from functools import partial
    return partial(cls.__new__, cls, *args, **kwargs)

def _encode(obj, encoding="utf-8", errors="strict"):
    # `_codecs.encode`, which the protocols without bytes write.
    return obj.encode(encoding, errors)

def _slotnames(cls):
    """Return a list of slot names for a given class.

    This needs to find slots defined by the class and its bases, so we
    can't simply return the __slots__ attribute.  We must walk down
    the Method Resolution Order and concatenate the __slots__ of each
    class found there.  (This assumes classes don't modify their
    __slots__ attribute to misrepresent their slots after the class is
    defined.)
    """

    # Get the value from a cache in the class if possible
    names = cls.__dict__.get("__slotnames__")
    if names is not None:
        return names

    # Not cached -- calculate the value
    names = []
    if not hasattr(cls, "__slots__"):
        # This class has no slots
        pass
    else:
        # Slots found -- gather slot names from all base classes
        for c in cls.__mro__:
            if "__slots__" in c.__dict__:
                slots = c.__dict__['__slots__']
                # if class has a single slot, it can be given as a string
                if isinstance(slots, str):
                    slots = (slots,)
                for name in slots:
                    # special descriptors
                    if name in ("__dict__", "__weakref__"):
                        continue
                    # mangled names
                    elif name.startswith('__') and not name.endswith('__'):
                        stripped = c.__name__.lstrip('_')
                        if stripped:
                            names.append('_%s%s' % (stripped, name))
                        else:
                            names.append(name)
                    else:
                        names.append(name)

    # Cache the outcome in the class if at all possible
    try:
        cls.__slotnames__ = names
    except:
        pass # But don't die if we can't

    return names

# A registry of extension codes.  This is an ad-hoc compression
# mechanism.  Whenever a global reference to <module>, <name> is about
# to be pickled, the (<module>, <name>) tuple is looked up here to see
# if it is a registered extension code for it.  Extension codes are
# universal, so that the meaning of a pickle does not depend on
# context.  (There are also some codes reserved for local use that
# don't have this restriction.)  Codes are positive ints; 0 is
# reserved.

_extension_registry = {}                # key -> code
_inverted_registry = {}                 # code -> key
_extension_cache = {}                   # code -> object
# Don't ever rebind those names:  pickling grabs a reference to them when
# it's initialized, and won't see a rebinding.

def add_extension(module, name, code):
    """Register an extension code."""
    code = int(code)
    if not 1 <= code <= 0x7fffffff:
        raise ValueError("code out of range")
    key = (module, name)
    if (_extension_registry.get(key) == code and
        _inverted_registry.get(code) == key):
        return # Redundant registrations are benign
    if key in _extension_registry:
        raise ValueError("key %s is already registered with code %s" %
                         (key, _extension_registry[key]))
    if code in _inverted_registry:
        raise ValueError("code %s is already in use for key %s" %
                         (code, _inverted_registry[code]))
    _extension_registry[key] = code
    _inverted_registry[code] = key

def remove_extension(module, name, code):
    """Unregister an extension code.  For testing only."""
    key = (module, name)
    if (_extension_registry.get(key) != code or
        _inverted_registry.get(code) != key):
        raise ValueError("key %s is not registered with code %s" %
                         (key, code))
    del _extension_registry[key]
    del _inverted_registry[code]
    if code in _extension_cache:
        del _extension_cache[code]

def clear_extension_cache():
    _extension_cache.clear()

class _WideInteger:
    # A number of more than 64 bits, which only `pickle` reads and writes.
    def __init__(self, digits):
        self.digits = digits

    def __repr__(self):
        return "0x" + self.digits


def _reduce_array2d(grid):
    # The engine's own two-dimensional list.
    cells = []
    for y, row in enumerate(grid.tolist()):
        for x, value in enumerate(row):
            cells.append(((x, y), value))
    return type(grid), (grid.width, grid.height), None, None, iter(cells)


def _reduce_vector(value):
    # The engine's own vectors, matrices and colors.
    names = "rgba" if hasattr(value, "r") else "xyzw"
    if type(value).__name__ == "mat3x3":
        parts = [value[row, column] for row in range(3) for column in range(3)]
    else:
        parts = [getattr(value, name) for name in names if hasattr(value, name)]
    return type(value), tuple(parts)
