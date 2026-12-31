"""Abstract base classes.

See https://docs.python.org/3.12/library/abc.html

The rules follow Lib/_py_abc.py of CPython 3.12. Copyright (c) 2001-2023 Python
Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""

from _abc import issubclass as _issubclass


def abstractmethod(funcobj):
    """A decorator indicating abstract methods."""
    funcobj.__isabstractmethod__ = True
    return funcobj


_FUNCTION = type(abstractmethod)
_NO_NAMES = frozenset()
_PLAIN_TYPES = (str, int, tuple, bool, bytes, float, type(None))


def _is_abstract(value):
    t = type(value)
    if t is _FUNCTION:
        d = value.__dict__
        return bool(d and d.get("__isabstractmethod__"))
    if t in _PLAIN_TYPES:
        return False
    if isinstance(value, property):
        return (bool(_unmarked) and value in _unmarked) or any(
            getattr(function, "__isabstractmethod__", False)
            for function in (value.fget, value.fset, value.fdel))
    if isinstance(value, (classmethod, staticmethod)):
        value = getattr(value, "__func__", None)
    return bool(getattr(value, "__isabstractmethod__", False))


def abstractclassmethod(callable):
    """A decorator indicating abstract classmethods."""
    return classmethod(abstractmethod(callable))


def abstractstaticmethod(callable):
    """A decorator indicating abstract staticmethods."""
    return staticmethod(abstractmethod(callable))


def abstractproperty(fget=None, fset=None, fdel=None, doc=None):
    """A decorator indicating abstract properties."""
    value = property(fget, fset, fdel, doc)
    for function in (fget, fset, fdel):
        try:
            abstractmethod(function)
            return value
        except AttributeError:      # None or a built-in function
            pass
    _unmarked.append(value)
    return value


_unmarked = []      # abstract properties without a function that can say so


_registry = {}      # abstract class -> classes registered with it
_children = {}      # abstract class -> its direct subclasses
_verdicts = {}      # abstract class -> {class: whether it counts}


def _set_up(cls):
    _is_abstract_base(cls)
    _registry[cls] = []
    _children[cls] = []
    base = cls.__base__
    if base in _children:
        _children[base].append(cls)
    _verdicts.clear()
    names = []
    for name, value in cls.__dict__.items():
        t = type(value)
        if t is _FUNCTION:
            d = value.__dict__
            if d and d.get("__isabstractmethod__"):
                names.append(name)
        elif t is str or t is tuple or value is None:
            continue
        elif _is_abstract(value):
            names.append(name)
    base_abstracts = getattr(base, "__abstractmethods__", ())
    if base_abstracts:
        for name in base_abstracts:
            if name not in names and _is_abstract(getattr(cls, name, None)):
                names.append(name)
    cls.__abstractmethods__ = frozenset(names) if names else _NO_NAMES


def update_abstractmethods(cls):
    """Recalculate the set of abstract methods of an abstract class."""
    if cls in _registry:
        _set_up(cls)
    return cls


def _register(cls, subclass):
    if not isinstance(subclass, type):
        raise TypeError("Can only register classes")
    if _issubclass(subclass, cls):
        return subclass
    if subclass in _registry and _subclass_check(subclass, cls):
        raise RuntimeError("Refusing to create an inheritance cycle")
    _registry[cls].append(subclass)
    _verdicts.clear()
    return subclass


def _subclass_check(cls, subclass):
    known = _verdicts.get(cls)
    if known is None:
        known = _verdicts[cls] = {}
    verdict = known.get(subclass)
    if verdict is None:
        verdict = known[subclass] = _decide(cls, subclass)
    return verdict


def _decide(cls, subclass):
    verdict = cls.__subclasshook__(subclass)
    if verdict is not NotImplemented:
        return bool(verdict)
    if _issubclass(subclass, cls):
        return True
    for other in _registry[cls]:
        if issubclass(subclass, other):
            return True
    for other in _children[cls]:
        if issubclass(subclass, other):
            return True
    return False


class ABC:
    """Helper class that provides a standard way to create an ABC using
    inheritance."""

    __slots__ = ()
    __abstractmethods__ = _NO_NAMES

    def __new__(cls, *args, **kwargs):
        names = cls.__abstractmethods__
        if names:
            names = sorted(names)
            raise TypeError(
                "Can't instantiate abstract class %s without an implementation "
                "for abstract method%s %s"
                % (cls.__name__, "" if len(names) == 1 else "s",
                   ", ".join(["'%s'" % name for name in names])))
        return object.__new__(cls)

    def __init_subclass__(cls, **kwargs):
        if kwargs:
            raise TypeError("%s.__init_subclass__() takes no keyword arguments"
                            % cls.__name__)
        _set_up(cls)

    @classmethod
    def __subclasshook__(cls, subclass):
        return NotImplemented

    @classmethod
    def register(cls, subclass):
        """Register a virtual subclass of an ABC."""
        return _register(cls, subclass)


_set_up(ABC)


def get_cache_token():
    """Returns the current ABC cache token."""
    return sum([len(classes) for classes in _registry.values()])
