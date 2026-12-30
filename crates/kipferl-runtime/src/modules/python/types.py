"""Names of built-in types.

See https://docs.python.org/3.12/library/types.html

This is Lib/types.py of CPython 3.12 without comments. Copyright (c) 2001-2023
Python Software Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""

import sys


def _f():
    pass


def _g():
    yield 1


class _C:
    def _m(self):
        pass


FunctionType = type(_f)
LambdaType = type(lambda: None)
GeneratorType = type(_g())
MethodType = type(_C()._m)
BuiltinFunctionType = type(len)
BuiltinMethodType = type(len)
ModuleType = type(sys)
NoneType = type(None)
NotImplementedType = type(NotImplemented)
UnionType = type(int | str)
EllipsisType = type(...)
CodeType = type(compile("0", "<types>", "eval"))


class GenericAlias:
    """The type of `list[int]` in CPython.

    The engine gives back `list` itself, so nothing is an instance yet.
    """

    def __new__(cls, origin, args):
        return origin[args]


class SimpleNamespace:
    """A simple attribute-based namespace."""

    def __init__(self, /, **kwargs):
        for name in kwargs:
            setattr(self, name, kwargs[name])

    def _entries(self):
        return list(self.__dict__.items())

    def __repr__(self):
        name = "namespace" if type(self) is SimpleNamespace else type(self).__name__
        return "%s(%s)" % (name, ", ".join(
            [f"{key}={value!r}" for key, value in self._entries()]))

    def __eq__(self, other):
        if isinstance(self, SimpleNamespace) and isinstance(other, SimpleNamespace):
            return dict(self._entries()) == dict(other._entries())
        return NotImplemented

    __hash__ = None

    def __reduce__(self):
        return type(self), (), self.__dict__


class MappingProxyType:
    """Read-only proxy of a mapping."""

    def __init__(self, mapping):
        if not hasattr(mapping, "keys") or not hasattr(mapping, "__getitem__"):
            raise TypeError("mappingproxy() argument must be a mapping, not %s"
                            % type(mapping).__name__)
        self._mapping = mapping

    def __reduce__(self):
        raise TypeError("cannot pickle 'mappingproxy' object")

    def __getitem__(self, key):
        return self._mapping[key]

    def __setitem__(self, key, value):
        raise TypeError("'mappingproxy' object does not support item assignment")

    def __delitem__(self, key):
        raise TypeError("'mappingproxy' object does not support item deletion")

    def __contains__(self, key):
        return key in self._mapping

    def __iter__(self):
        return iter(self._mapping)

    def __len__(self):
        return len(self._mapping)

    def __reversed__(self):
        return reversed(self._mapping)

    def __hash__(self):
        return hash(self._mapping)

    def __eq__(self, other):
        return self._mapping == (other._mapping if isinstance(other, MappingProxyType)
                                 else other)

    def __or__(self, other):
        return self._mapping | (other._mapping if isinstance(other, MappingProxyType)
                                else other)

    def __ror__(self, other):
        return other | self._mapping

    def __repr__(self):
        return "mappingproxy(%r)" % (self._mapping,)

    def __str__(self):
        return str(self._mapping)

    def get(self, key, default=None):
        """Return the value for key if key is in the mapping, else default."""
        return self._mapping.get(key, default)

    def keys(self):
        """D.keys() -> a set-like object providing a view on D's keys"""
        return self._mapping.keys()

    def values(self):
        """D.values() -> an object providing a view on D's values"""
        return self._mapping.values()

    def items(self):
        """D.items() -> a set-like object providing a view on D's items"""
        return self._mapping.items()

    def copy(self):
        """D.copy() -> a shallow copy of D"""
        return self._mapping.copy()


def new_class(name, bases=(), kwds=None, exec_body=None):
    """Create a class object dynamically."""
    namespace = {}
    if exec_body is not None:
        exec_body(namespace)
    return type(name, tuple(bases), namespace)


class DynamicClassAttribute:
    """Route attribute access on a class to __getattr__."""

    def __init__(self, fget=None, fset=None, fdel=None, doc=None):
        self.fget = fget
        self.fset = fset
        self.fdel = fdel
        self.__doc__ = doc or getattr(fget, "__doc__", None)
        self.overwrite_doc = doc is None
        self.__isabstractmethod__ = bool(getattr(fget, "__isabstractmethod__", False))

    def __get__(self, instance, ownerclass=None):
        if instance is None:
            if self.__isabstractmethod__:
                return self
            raise AttributeError()
        if self.fget is None:
            raise AttributeError("unreadable attribute")
        return self.fget(instance)

    def __set__(self, instance, value):
        if self.fset is None:
            raise AttributeError("can't set attribute")
        self.fset(instance, value)

    def __delete__(self, instance):
        if self.fdel is None:
            raise AttributeError("can't delete attribute")
        self.fdel(instance)

    def _with(self, fget, fset, fdel):
        doc = getattr(fget, "__doc__", None) if self.overwrite_doc else None
        result = type(self)(fget, fset, fdel, doc or self.__doc__)
        result.overwrite_doc = self.overwrite_doc
        return result

    def getter(self, fget):
        return self._with(fget, self.fset, self.fdel)

    def setter(self, fset):
        return self._with(self.fget, fset, self.fdel)

    def deleter(self, fdel):
        return self._with(self.fget, self.fset, fdel)


__all__ = ["FunctionType", "LambdaType", "GeneratorType", "MethodType",
           "BuiltinFunctionType", "BuiltinMethodType", "ModuleType", "NoneType",
           "NotImplementedType", "EllipsisType", "CodeType", "GenericAlias", "UnionType",
           "SimpleNamespace", "MappingProxyType", "new_class",
           "DynamicClassAttribute"]
