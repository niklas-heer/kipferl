"""Signatures of callables, for the module `inspect`.

The engine provides `_signature_data()`. The rules and texts follow
Lib/inspect.py of CPython 3.12. Copyright (c) 2001-2023 Python Software
Foundation; All Rights Reserved. See LICENSE-PSF.txt.
"""

import enum
import sys
from keyword import iskeyword
from types import FunctionType, MappingProxyType, MethodType


class _empty:
    """Marker object for Signature.empty and Parameter.empty."""


class _ParameterKind(enum.IntEnum):
    POSITIONAL_ONLY = 0
    POSITIONAL_OR_KEYWORD = 1
    VAR_POSITIONAL = 2
    KEYWORD_ONLY = 3
    VAR_KEYWORD = 4

    def __str__(self):
        return self.name

    @property
    def description(self):
        return ("positional-only", "positional or keyword", "variadic positional",
                "keyword-only", "variadic keyword")[self.value]


_POSITIONAL_ONLY = _ParameterKind.POSITIONAL_ONLY
_POSITIONAL_OR_KEYWORD = _ParameterKind.POSITIONAL_OR_KEYWORD
_VAR_POSITIONAL = _ParameterKind.VAR_POSITIONAL
_KEYWORD_ONLY = _ParameterKind.KEYWORD_ONLY
_VAR_KEYWORD = _ParameterKind.VAR_KEYWORD


class _void:
    """A private marker - used in Parameter & Signature."""


def get_annotations(obj, *, globals=None, locals=None, eval_str=False):
    """Compute the annotations dict for a function, a class or a module.

    With eval_str, strings are evaluated in the module that defines the object,
    or in the given globals and locals.
    """
    if not isinstance(obj, (type, type(sys))) and not callable(obj):
        raise TypeError(f"{obj!r} is not a module, class, or callable.")
    annotations = getattr(obj, "__annotations__", None)
    if annotations is None:
        return {}
    if not isinstance(annotations, dict):
        raise ValueError(f"{obj!r}.__annotations__ is neither a dict nor None")
    annotations = dict(annotations)
    if not eval_str or not annotations:
        return annotations
    if globals is None:
        name = obj.__name__ if isinstance(obj, type(sys)) else getattr(obj, "__module__", None)
        globals = dict(vars(sys.modules[name])) if name in sys.modules else {}
        if locals is None and isinstance(obj, type):
            locals = dict(vars(obj))
    if locals is None:
        locals = globals
    return {name: eval(value, globals, locals) if isinstance(value, str) else value
            for name, value in annotations.items()}


def formatannotation(annotation, base_module=None):
    if isinstance(annotation, type):
        if annotation.__module__ in ("builtins", base_module):
            return annotation.__qualname__
        return annotation.__module__ + "." + annotation.__qualname__
    if type(annotation).__module__ == "typing":
        import re
        return re.sub(r"[\w\.]+", lambda match: match.group().removeprefix("typing."),
                      repr(annotation))
    return repr(annotation)


class Parameter:
    """Represents a parameter in a function signature."""

    POSITIONAL_ONLY = _POSITIONAL_ONLY
    POSITIONAL_OR_KEYWORD = _POSITIONAL_OR_KEYWORD
    VAR_POSITIONAL = _VAR_POSITIONAL
    KEYWORD_ONLY = _KEYWORD_ONLY
    VAR_KEYWORD = _VAR_KEYWORD

    empty = _empty

    def __init__(self, name, kind, *, default=_empty, annotation=_empty):
        try:
            self._kind = _ParameterKind(kind)
        except ValueError:
            raise ValueError(f"value {kind!r} is not a valid Parameter.kind")
        if default is not _empty and self._kind in (_VAR_POSITIONAL, _VAR_KEYWORD):
            raise ValueError(f"{self._kind.description} parameters cannot have default values")
        self._default = default
        self._annotation = annotation

        if name is _empty:
            raise ValueError("name is a required attribute for Parameter")
        if not isinstance(name, str):
            raise TypeError(f"name must be a str, not a {type(name).__name__}")
        if name[:1] == "." and name[1:].isdigit():
            # the implicit argument of a comprehension
            if self._kind != _POSITIONAL_OR_KEYWORD:
                raise ValueError("implicit arguments must be passed as "
                                 f"positional or keyword arguments, not {self._kind.description}")
            self._kind = _POSITIONAL_ONLY
            name = f"implicit{name[1:]}"
        is_keyword = iskeyword(name) and self._kind is not _POSITIONAL_ONLY
        if is_keyword or not name.isidentifier():
            raise ValueError(f"{name!r} is not a valid parameter name")
        self._name = name

    def __reduce__(self):
        return (type(self), (self._name, self._kind),
                {'_default': self._default, '_annotation': self._annotation})

    def __setstate__(self, state):
        self._default = state['_default']
        self._annotation = state['_annotation']

    @property
    def name(self):
        return self._name

    @property
    def default(self):
        return self._default

    @property
    def annotation(self):
        return self._annotation

    @property
    def kind(self):
        return self._kind

    def replace(self, *, name=_void, kind=_void, annotation=_void, default=_void):
        """Creates a customized copy of the Parameter."""
        return type(self)(
            self._name if name is _void else name,
            self._kind if kind is _void else kind,
            default=self._default if default is _void else default,
            annotation=self._annotation if annotation is _void else annotation)

    def __str__(self):
        formatted = self._name
        if self._annotation is not _empty:
            formatted = f"{formatted}: {formatannotation(self._annotation)}"
        if self._default is not _empty:
            equals = " = " if self._annotation is not _empty else "="
            formatted = formatted + equals + repr(self._default)
        if self._kind is _VAR_POSITIONAL:
            formatted = "*" + formatted
        elif self._kind is _VAR_KEYWORD:
            formatted = "**" + formatted
        return formatted

    def __repr__(self):
        return f'<{self.__class__.__name__} "{self}">'

    def __hash__(self):
        return hash((self._name, self._kind, self._annotation, self._default))

    def __eq__(self, other):
        if self is other:
            return True
        if not isinstance(other, Parameter):
            return NotImplemented
        return (self._name == other._name and self._kind == other._kind
                and self._default == other._default and self._annotation == other._annotation)


class Signature:
    """A Signature object represents the overall signature of a function."""

    empty = _empty
    _parameter_cls = Parameter

    def __init__(self, parameters=None, *, return_annotation=_empty):
        params = {}
        if parameters is not None:
            top_kind = _POSITIONAL_ONLY
            seen_default = False
            for param in parameters:
                name, kind = param.name, param.kind
                if kind < top_kind:
                    raise ValueError(f"wrong parameter order: {top_kind.description} parameter "
                                     f"before {kind.description} parameter")
                top_kind = kind
                if kind in (_POSITIONAL_ONLY, _POSITIONAL_OR_KEYWORD):
                    if param.default is not _empty:
                        seen_default = True
                    elif seen_default:
                        raise ValueError("non-default argument follows default argument")
                if name in params:
                    raise ValueError(f"duplicate parameter name: {name!r}")
                params[name] = param
        self._parameters = MappingProxyType(params)
        self._return_annotation = return_annotation

    def __reduce__(self):
        return (type(self), (tuple(self._parameters.values()),),
                {'_return_annotation': self._return_annotation})

    def __setstate__(self, state):
        self._return_annotation = state['_return_annotation']

    @classmethod
    def from_callable(cls, obj, *, follow_wrapped=True, globals=None, locals=None, eval_str=False):
        """Constructs Signature for the given callable object."""
        return _signature_of(cls, obj, follow_wrapped, globals, locals, eval_str)

    @property
    def parameters(self):
        return self._parameters

    @property
    def return_annotation(self):
        return self._return_annotation

    def replace(self, *, parameters=_void, return_annotation=_void):
        """Creates a customized copy of the Signature."""
        return type(self)(
            self.parameters.values() if parameters is _void else parameters,
            return_annotation=self._return_annotation if return_annotation is _void
            else return_annotation)

    def _hash_basis(self):
        params = tuple([param for param in self.parameters.values() if param.kind != _KEYWORD_ONLY])
        kwo_params = {param.name: param for param in self.parameters.values()
                      if param.kind == _KEYWORD_ONLY}
        return params, kwo_params, self.return_annotation

    def __hash__(self):
        params, kwo_params, return_annotation = self._hash_basis()
        return hash((params, frozenset(kwo_params.values()), return_annotation))

    def __eq__(self, other):
        if self is other:
            return True
        if not isinstance(other, Signature):
            return NotImplemented
        return self._hash_basis() == other._hash_basis()

    def __repr__(self):
        return f"<{self.__class__.__name__} {self}>"

    def __str__(self):
        result = []
        render_pos_only_separator = False
        render_kw_only_separator = True
        for param in self.parameters.values():
            kind = param.kind
            if kind == _POSITIONAL_ONLY:
                render_pos_only_separator = True
            elif render_pos_only_separator:
                result.append("/")
                render_pos_only_separator = False
            if kind == _VAR_POSITIONAL:
                render_kw_only_separator = False
            elif kind == _KEYWORD_ONLY and render_kw_only_separator:
                result.append("*")
                render_kw_only_separator = False
            result.append(str(param))
        if render_pos_only_separator:
            result.append("/")
        rendered = "({})".format(", ".join(result))
        if self.return_annotation is not _empty:
            rendered += " -> {}".format(formatannotation(self.return_annotation))
        return rendered


def _without_first(sig):
    """The signature of a bound method: without `self`."""
    params = list(sig.parameters.values())
    if not params or params[0].kind in (_VAR_KEYWORD, _KEYWORD_ONLY):
        raise ValueError("invalid method signature")
    if params[0].kind is not _VAR_POSITIONAL:
        params = params[1:]
    return sig.replace(parameters=params)


def _without_partial(sig, partial):
    """The signature of a functools.partial object: without what it passes already."""
    params = []
    keywords = dict(partial.keywords)
    given = len(partial.args)
    keyword_only = False
    for param in sig.parameters.values():
        kind = param.kind
        if kind in (_POSITIONAL_ONLY, _POSITIONAL_OR_KEYWORD) and given:
            given -= 1
            if param.name in keywords and kind is _POSITIONAL_OR_KEYWORD:
                raise ValueError(f"partial object {partial!r} has incorrect arguments")
            continue
        if kind is _VAR_POSITIONAL:
            given = 0
            if keyword_only:
                continue
        elif kind is _VAR_KEYWORD:
            keywords.clear()
        elif kind is not _POSITIONAL_ONLY and param.name in keywords:
            param = param.replace(default=keywords.pop(param.name))
            keyword_only = True if kind is _POSITIONAL_OR_KEYWORD else keyword_only
        if keyword_only and kind is _POSITIONAL_OR_KEYWORD:
            param = param.replace(kind=_KEYWORD_ONLY)
        params.append(param)
    if given or keywords:
        raise ValueError(f"partial object {partial!r} has incorrect arguments")
    return sig.replace(parameters=params)


def _unwrap(func):
    seen = [func]
    while hasattr(func, "__wrapped__") and not hasattr(func, "__signature__"):
        if func.__wrapped__ is func:
            break
        func = func.__wrapped__
        if any(func is known for known in seen):
            raise ValueError("wrapper loop when unwrapping {!r}".format(seen[0]))
        seen.append(func)
    return func


def _signature_of(cls, obj, follow_wrapped, globals, locals, eval_str):
    def inner(obj):
        return _signature_of(cls, obj, follow_wrapped, globals, locals, eval_str)

    if not callable(obj):
        raise TypeError("{!r} is not a callable object".format(obj))
    if isinstance(obj, MethodType):
        return _without_first(inner(obj.__func__))
    if follow_wrapped:
        obj = _unwrap(obj)
        if isinstance(obj, MethodType):
            return inner(obj)
    sig = getattr(obj, "__signature__", None)
    if sig is not None:
        if not isinstance(sig, Signature):
            raise TypeError("unexpected object {!r} in __signature__ attribute".format(sig))
        return sig

    if isinstance(obj, FunctionType):
        annotations = get_annotations(obj, globals=globals, locals=locals, eval_str=eval_str)
        return cls([cls._parameter_cls(entry[0], entry[1],
                                       default=entry[2] if len(entry) > 2 else _empty,
                                       annotation=annotations.get(entry[0], _empty))
                    for entry in _signature_data(obj)],
                   return_annotation=annotations.get("return", _empty))

    from functools import partial
    if isinstance(obj, partial):
        return _without_partial(inner(obj.func), obj)

    if isinstance(obj, type):
        for base in obj.__mro__:
            for name in ("__new__", "__init__"):
                method = base.__dict__.get(name)
                if isinstance(method, staticmethod):
                    method = method.__func__
                # not the constructors of built-in types, and not that of ABC, which takes anything
                if type(method) is FunctionType and method.__module__ != "abc":
                    return _without_first(inner(method))
        if all(base is object or base.__module__ != "builtins" for base in obj.__mro__):
            return cls([])
        raise ValueError("no signature found for builtin type {!r}".format(obj))

    call = getattr(type(obj), "__call__", None)
    if isinstance(call, FunctionType):
        return _without_first(inner(call))
    raise ValueError("no signature found for builtin {!r}".format(obj))


def signature(obj, *, follow_wrapped=True, globals=None, locals=None, eval_str=False):
    """Get a signature object for the passed callable."""
    return Signature.from_callable(obj, follow_wrapped=follow_wrapped, globals=globals,
                                   locals=locals, eval_str=eval_str)


_is_generator_function = isgeneratorfunction


def isgeneratorfunction(obj):
    """Return true if the object is a user-defined generator function."""
    from functools import partial
    while isinstance(obj, MethodType):
        obj = obj.__func__
    while isinstance(obj, partial):
        obj = obj.func
    return _is_generator_function(obj)
