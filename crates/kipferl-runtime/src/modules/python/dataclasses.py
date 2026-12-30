# Copyright (c) 2001 Python Software Foundation; All Rights Reserved.
# Adapted for Kipferl from CPython 3.12 Lib/dataclasses.py; see LICENSE-PSF.txt.
# All methods of a class are compiled at once.
import copy
import re
import sys
from types import MappingProxyType

__all__ = ['dataclass', 'field', 'Field', 'FrozenInstanceError', 'InitVar', 'KW_ONLY', 'MISSING',
           'fields', 'asdict', 'astuple', 'make_dataclass', 'replace', 'is_dataclass']


class FrozenInstanceError(AttributeError):
    pass


class _HAS_DEFAULT_FACTORY_CLASS:
    def __repr__(self):
        return '<factory>'


_HAS_DEFAULT_FACTORY = _HAS_DEFAULT_FACTORY_CLASS()


class _MISSING_TYPE:
    pass


MISSING = _MISSING_TYPE()


class _KW_ONLY_TYPE:
    pass


KW_ONLY = _KW_ONLY_TYPE()


class _FIELD_BASE:
    def __init__(self, name):
        self.name = name

    def __repr__(self):
        return self.name


_FIELD = _FIELD_BASE('_FIELD')
_FIELD_CLASSVAR = _FIELD_BASE('_FIELD_CLASSVAR')
_FIELD_INITVAR = _FIELD_BASE('_FIELD_INITVAR')

_FIELDS = '__dataclass_fields__'
_PARAMS = '__dataclass_params__'
_POST_INIT_NAME = '__post_init__'
_MODULE_IDENTIFIER_RE = re.compile(r'^(?:\s*(\w+)\s*\.)?\s*(\w+)')
_ATOMIC_TYPES = {type(None), bool, int, float, str, bytes, type(...), type(NotImplemented),
                 type(re.compile), type(len), type, range, property}


def _defaults_may_be_names():
    try:
        exec('def f(a=len): pass', {})
    except SyntaxError:
        return False
    return True


_NAMED_DEFAULTS = _defaults_may_be_names()


def _tuples_have_every_comparison():
    try:
        () <= ()
    except TypeError:
        return False
    return True


_TUPLE_COMPARISONS = _tuples_have_every_comparison()


def _own(cls, name):
    if name in cls.__dict__:
        return cls.__dict__[name]
    return MISSING


def _bases(cls):
    # Every base class except object, the most basic one first.
    if hasattr(cls, '__mro__'):
        return [b for b in reversed(cls.__mro__[1:])]
    found = []
    base = cls.__base__
    while base is not None and base is not object:
        found.append(base)
        base = base.__base__
    found.reverse()
    return found


def _qualname(cls):
    return getattr(cls, '__qualname__', cls.__name__)


class InitVar:
    def __init__(self, type):
        self.type = type

    def __repr__(self):
        type_name = getattr(self.type, '__name__', None)
        if type_name is None:
            type_name = repr(self.type)
        return f'dataclasses.InitVar[{type_name}]'

    @classmethod
    def __class_getitem__(cls, type):
        return InitVar(type)


_EMPTY_METADATA = MappingProxyType({})


class Field:
    __slots__ = ('name', 'type', 'default', 'default_factory', 'repr', 'hash', 'init', 'compare',
                 'metadata', 'kw_only', '_field_type')

    def __init__(self, default, default_factory, init, repr, hash, compare,
                 metadata, kw_only):
        self.name = None
        self.type = None
        self.default = default
        self.default_factory = default_factory
        self.init = init
        self.repr = repr
        self.hash = hash
        self.compare = compare
        self.metadata = _EMPTY_METADATA if metadata is None else MappingProxyType(metadata)
        self.kw_only = kw_only
        self._field_type = None

    def __repr__(self):
        parts = []
        for name in ('name', 'type', 'default', 'default_factory', 'init', 'repr', 'hash',
                     'compare', 'metadata', 'kw_only'):
            parts.append(f'{name}={getattr(self, name)!r}')
        parts.append(f'_field_type={self._field_type}')
        return 'Field(' + ','.join(parts) + ')'


class _DataclassParams:
    def __init__(self, options):
        self._names = list(options)
        for name, value in options.items():
            setattr(self, name, value)

    def __repr__(self):
        return '_DataclassParams(' + ','.join([f'{n}={getattr(self, n)!r}' for n in self._names]) + ')'


# The defaults are not in the signature because MISSING is not a literal.
def field(**options):
    default = options.pop('default', MISSING)
    default_factory = options.pop('default_factory', MISSING)
    result = Field(default, default_factory, options.pop('init', True),
                   options.pop('repr', True), options.pop('hash', None),
                   options.pop('compare', True), options.pop('metadata', None),
                   options.pop('kw_only', MISSING))
    for name in options:
        raise TypeError(f"field() got an unexpected keyword argument '{name}'")
    if default is not MISSING and default_factory is not MISSING:
        raise ValueError('cannot specify both default and default_factory')
    return result


def _parameter(f, defaults):
    # The text of one parameter, and the line that applies a default which the
    # parameter list itself cannot express.
    if f.default is MISSING and f.default_factory is MISSING:
        return f.name, None
    default = '_dflt_' + f.name
    if f.default_factory is not MISSING:
        defaults[default] = f.default_factory
        value = '_FACTORY'
    else:
        defaults[default] = f.default
        value = default
    if _NAMED_DEFAULTS:
        return f'{f.name}={value}', None
    return f'{f.name}=...', f'if {f.name} is ...: {f.name} = {value}'


def _init_source(fields, std_fields, kw_only_fields, frozen, has_post_init, self_name, slots,
                 defaults):
    seen_default = False
    for f in std_fields:
        if not (f.default is MISSING and f.default_factory is MISSING):
            seen_default = True
        elif seen_default:
            raise TypeError(f'non-default argument {f.name!r} follows default argument')

    parameters = [self_name]
    lines = []
    for f in std_fields + kw_only_fields:
        if f.kw_only and '*' not in parameters:
            parameters.append('*')
        parameter, line = _parameter(f, defaults)
        parameters.append(parameter)
        if line:
            lines.append(line)
    for f in fields:
        default = '_dflt_' + f.name
        value = f.name
        if f.default_factory is not MISSING:
            defaults[default] = f.default_factory
            value = default + '()'
            if f.init:
                value += f' if {f.name} is _FACTORY else {f.name}'
        elif not f.init:
            if not slots or f.default is MISSING:
                continue
            defaults[default] = f.default
            value = default
        if f._field_type is _FIELD_INITVAR:
            continue
        if frozen:
            lines.append(f'_object.__setattr__({self_name}, {f.name!r}, {value})')
        else:
            lines.append(f'{self_name}.{f.name} = {value}')
    if has_post_init:
        arguments = ', '.join([f.name for f in fields if f._field_type is _FIELD_INITVAR])
        lines.append(f'{self_name}.{_POST_INIT_NAME}({arguments})')
    return _function('__init__', parameters, lines or ['pass'])


def _function(name, parameters, lines):
    return f' def {name}({", ".join(parameters)}):\n' + ''.join([f'  {line}\n' for line in lines])


def _tuple_str(obj_name, fields):
    return '(' + ''.join([f'{obj_name}.{f.name}, ' for f in fields]) + ')'


def _repr_source(fields):
    parts = ', '.join([f'{f.name}={{self.{f.name}!r}}' for f in fields])
    return _function('__repr__', ['self'], [
        'key = id(self)',
        'if key in _running: return "..."',
        '_running.add(key)',
        'try:',
        f' return _qualname(type(self)) + f"({parts})"',
        'finally:',
        ' _running.discard(key)'])


def _compare_source(name, op, fields):
    left, right = _tuple_str("self", fields), _tuple_str("other", fields)
    if op in ('>', '<=') and not _TUPLE_COMPARISONS:
        left, right = right, left
    if op in ('==', '<') or _TUPLE_COMPARISONS:
        result = f'{left} {op} {right}'
    elif op == '>':
        result = f'{left} < {right}'
    else:
        result = f'not {left} < {right}'
    return _function(name, ['self', 'other'], [
        'if type(other) is type(self):',
        f' return {result}',
        'return NotImplemented'])


def _frozen_source(fields):
    condition = 'if type(self) is _cls'
    if fields:
        condition += ' or name in {' + ', '.join([repr(f.name) for f in fields]) + '}'
    return (_function('__setattr__', ['self', 'name', 'value'], [
                f'{condition}: raise _Frozen(f"cannot assign to field {{name!r}}")',
                'super(_cls, self).__setattr__(name, value)'])
            + _function('__delattr__', ['self', 'name'], [
                f'{condition}: raise _Frozen(f"cannot delete field {{name!r}}")',
                'super(_cls, self).__delattr__(name)']))


def _is_type(annotation, cls, names, module_name, target):
    # Whether an annotation, often a string, names a class of this module or
    # of typing in the module of `cls`.
    if not isinstance(annotation, str):
        return annotation is target or getattr(annotation, '__origin__', None) is target
    found = _MODULE_IDENTIFIER_RE.match(annotation.strip('\'"'))
    if not found or found.group(2) not in names:
        return False
    module = sys.modules.get(cls.__module__)
    if module is None:
        return True
    prefix = found.group(1)
    if prefix:
        return getattr(getattr(module, prefix, None), '__name__', None) == module_name
    return getattr(module, found.group(2), None) is target


def _typing_classvar():
    typing = sys.modules.get('typing')
    return getattr(typing, 'ClassVar', MISSING)


def _get_field(cls, a_name, a_type, default_kw_only):
    default = getattr(cls, a_name, MISSING)
    if isinstance(default, Field):
        f = default
    else:
        f = Field(default, MISSING, True, True, None, True, None, MISSING)
    f.name = a_name
    f.type = a_type

    f._field_type = _FIELD
    if _is_type(a_type, cls, ('ClassVar',), 'typing', _typing_classvar()):
        f._field_type = _FIELD_CLASSVAR
    elif isinstance(a_type, InitVar) or _is_type(a_type, cls, ('InitVar',), 'dataclasses', InitVar):
        f._field_type = _FIELD_INITVAR

    if f._field_type is not _FIELD:
        if f.default_factory is not MISSING:
            raise TypeError(f'field {f.name} cannot have a default factory')

    if f._field_type is not _FIELD_CLASSVAR:
        if f.kw_only is MISSING:
            f.kw_only = default_kw_only
    elif f.kw_only is not MISSING:
        raise TypeError(f'field {f.name} is a ClassVar but specifies kw_only')

    if f._field_type is _FIELD and getattr(type(f.default), '__hash__', 0) is None:
        raise ValueError(f'mutable default {type(f.default)} for field '
                         + f'{f.name} is not allowed: use default_factory')
    return f


def _process_class(cls, options):
    fields = {}
    init, repr, eq, order = options['init'], options['repr'], options['eq'], options['order']
    unsafe_hash, frozen, kw_only = options['unsafe_hash'], options['frozen'], options['kw_only']
    slots = options['slots']
    module = sys.modules.get(cls.__module__)
    setattr(cls, _PARAMS, _DataclassParams(options))

    any_frozen_base = False
    has_dataclass_bases = False
    inherited = {}
    for b in _bases(cls):
        base_fields = getattr(b, _FIELDS, None)
        if base_fields is not None:
            has_dataclass_bases = True
            for f in base_fields.values():
                fields[f.name] = f
            if getattr(b, _PARAMS).frozen:
                any_frozen_base = True
        inherited = getattr(b, '__annotations__', inherited)

    cls_annotations = getattr(cls, '__annotations__', {})
    if cls_annotations is inherited:
        cls_annotations = {}

    cls_fields = []
    KW_ONLY_seen = False
    for name, type_ in cls_annotations.items():
        if type_ is KW_ONLY or _is_type(type_, cls, ('KW_ONLY',), 'dataclasses', KW_ONLY):
            if KW_ONLY_seen:
                raise TypeError(f'{name!r} is KW_ONLY, but KW_ONLY has already been specified')
            KW_ONLY_seen = True
            kw_only = True
        else:
            cls_fields.append(_get_field(cls, name, type_, kw_only))

    for f in cls_fields:
        fields[f.name] = f
        if isinstance(getattr(cls, f.name, None), Field):
            if f.default is MISSING:
                delattr(cls, f.name)
            else:
                setattr(cls, f.name, f.default)

    for name, value in list(cls.__dict__.items()):
        if isinstance(value, Field) and name not in cls_annotations:
            raise TypeError(f'{name!r} is a field but has no type annotation')

    if has_dataclass_bases:
        if any_frozen_base and not frozen:
            raise TypeError('cannot inherit non-frozen dataclass from a frozen one')
        if not any_frozen_base and frozen:
            raise TypeError('cannot inherit frozen dataclass from a non-frozen one')

    setattr(cls, _FIELDS, fields)

    class_hash = _own(cls, '__hash__')
    has_explicit_hash = not (class_hash is MISSING or
                             (class_hash is None and _own(cls, '__eq__') is not MISSING))
    if order and not eq:
        raise ValueError('eq must be true if order is true')

    init_fields = [f for f in fields.values() if f._field_type is not _FIELD_CLASSVAR]
    std_fields = [f for f in init_fields if f.init and not f.kw_only]
    kw_only_fields = [f for f in init_fields if f.init and f.kw_only]
    field_list = [f for f in fields.values() if f._field_type is _FIELD]
    compared = [f for f in field_list if f.compare]

    defaults = {'_FACTORY': _HAS_DEFAULT_FACTORY, '_object': object, '_running': set(),
                '_qualname': _qualname, '_Frozen': FrozenInstanceError, '_cls': cls}
    sources = []
    names = []

    def add(name, source):
        names.append(name)
        sources.append(source)

    if init and _own(cls, '__init__') is MISSING:
        add('__init__', _init_source(init_fields, std_fields, kw_only_fields, frozen,
                                     hasattr(cls, _POST_INIT_NAME),
                                     '__dataclass_self__' if 'self' in fields else 'self',
                                     slots, defaults))
    if repr and _own(cls, '__repr__') is MISSING:
        add('__repr__', _repr_source([f for f in field_list if f.repr]))
    if eq and _own(cls, '__eq__') is MISSING:
        add('__eq__', _compare_source('__eq__', '==', compared))
    if order:
        for name, op in (('__lt__', '<'), ('__le__', '<='), ('__gt__', '>'), ('__ge__', '>=')):
            if _own(cls, name) is not MISSING:
                raise TypeError(f'Cannot overwrite attribute {name} in class {cls.__name__}. '
                                + 'Consider using functools.total_ordering')
            add(name, _compare_source(name, op, compared))
    if frozen:
        for name in ('__setattr__', '__delattr__'):
            if _own(cls, name) is not MISSING:
                raise TypeError(f'Cannot overwrite attribute {name} in class {cls.__name__}')
        names.extend(['__setattr__', '__delattr__'])
        sources.append(_frozen_source(field_list))

    set_none = False
    if unsafe_hash and has_explicit_hash:
        raise TypeError(f'Cannot overwrite attribute __hash__ in class {cls.__name__}')
    if unsafe_hash or (eq and frozen and not has_explicit_hash):
        hashed = [f for f in field_list if (f.compare if f.hash is None else f.hash)]
        add('__hash__', _function('__hash__', ['self'], [f'return hash({_tuple_str("self", hashed)})']))
    elif eq and not has_explicit_hash:
        set_none = True

    if names:
        source = (f'def _create({", ".join(defaults)}):\n' + ''.join(sources)
                  + f' return [{", ".join(names)}]\n')
        namespace = {}
        exec(source, {} if module is None else module.__dict__, namespace)
        for name, function in zip(names, namespace['_create'](**defaults)):
            function.__qualname__ = f'{_qualname(cls)}.{name}'
            if name == '__repr__':
                function.__wrapped__ = function
            elif name == '__init__':
                function.__annotations__ = {f.name: f.type for f in std_fields + kw_only_fields}
                function.__annotations__['return'] = None
            setattr(cls, name, function)
    if set_none:
        cls.__hash__ = None

    if options['match_args'] and _own(cls, '__match_args__') is MISSING:
        cls.__match_args__ = tuple([f.name for f in std_fields])

    if options['weakref_slot'] and not slots:
        raise TypeError('weakref_slot is True but slots is False')
    if slots:
        if _own(cls, '__slots__') is not MISSING:
            raise TypeError(f'{cls.__name__} already specifies __slots__')
        cls.__slots__ = tuple([f.name for f in cls_fields if f._field_type is _FIELD])
        if options['frozen']:
            # The attributes of a frozen object cannot be set the usual way.
            if _own(cls, '__getstate__') is MISSING:
                cls.__getstate__ = _dataclass_getstate
            if _own(cls, '__setstate__') is MISSING:
                cls.__setstate__ = _dataclass_setstate
    return cls


def _dataclass_getstate(self):
    return [getattr(self, f.name) for f in fields(self)]


def _dataclass_setstate(self, state):
    for field, value in zip(fields(self), state):
        object.__setattr__(self, field.name, value)


def dataclass(cls=None, /, *, init=True, repr=True, eq=True, order=False,
              unsafe_hash=False, frozen=False, match_args=True,
              kw_only=False, slots=False, weakref_slot=False):
    options = {'init': init, 'repr': repr, 'eq': eq, 'order': order, 'unsafe_hash': unsafe_hash,
               'frozen': frozen, 'match_args': match_args, 'kw_only': kw_only, 'slots': slots,
               'weakref_slot': weakref_slot}
    if cls is None:
        return lambda decorated: _process_class(decorated, options)
    return _process_class(cls, options)


def fields(class_or_instance):
    found = getattr(class_or_instance, _FIELDS, None)
    if found is None:
        raise TypeError('must be called with a dataclass type or instance')
    return tuple([f for f in found.values() if f._field_type is _FIELD])


def _is_dataclass_instance(obj):
    return hasattr(type(obj), _FIELDS)


def is_dataclass(obj):
    return hasattr(obj if isinstance(obj, type) else type(obj), _FIELDS)


def asdict(obj, *, dict_factory=None):
    if not _is_dataclass_instance(obj):
        raise TypeError("asdict() should be called on dataclass instances")
    return _asdict_inner(obj, dict_factory or dict)


def _asdict_inner(obj, dict_factory):
    kind = type(obj)
    if kind in _ATOMIC_TYPES:
        return obj
    if hasattr(kind, _FIELDS):
        if dict_factory is dict:
            return {f.name: _asdict_inner(getattr(obj, f.name), dict) for f in fields(obj)}
        return dict_factory([(f.name, _asdict_inner(getattr(obj, f.name), dict_factory))
                             for f in fields(obj)])
    return _convert(obj, kind, lambda value: _asdict_inner(value, dict_factory))


def _convert(obj, kind, convert):
    if isinstance(obj, tuple) and hasattr(obj, '_fields'):
        return kind(*[convert(v) for v in obj])
    if isinstance(obj, (list, tuple)):
        return kind([convert(v) for v in obj])
    if isinstance(obj, dict):
        if hasattr(kind, 'default_factory'):
            result = kind(obj.default_factory)
            for k, v in obj.items():
                result[convert(k)] = convert(v)
            return result
        return kind([(convert(k), convert(v)) for k, v in obj.items()])
    return copy.deepcopy(obj)


def astuple(obj, *, tuple_factory=None):
    if not _is_dataclass_instance(obj):
        raise TypeError("astuple() should be called on dataclass instances")
    return _astuple_inner(obj, tuple_factory or tuple)


def _astuple_inner(obj, tuple_factory):
    kind = type(obj)
    if kind in _ATOMIC_TYPES:
        return obj
    if hasattr(kind, _FIELDS):
        return tuple_factory([_astuple_inner(getattr(obj, f.name), tuple_factory)
                              for f in fields(obj)])
    return _convert(obj, kind, lambda value: _astuple_inner(value, tuple_factory))


def make_dataclass(cls_name, fields, *, bases=None, namespace=None, module=None, **options):
    import keyword
    seen = set()
    annotations = {}
    defaults = {}
    for item in fields:
        if isinstance(item, str):
            name = item
            tp = 'typing.Any'
        elif len(item) == 2:
            name, tp = item
        elif len(item) == 3:
            name, tp, spec = item
            defaults[name] = spec
        else:
            raise TypeError(f'Invalid field: {item!r}')

        if not isinstance(name, str) or not name.isidentifier():
            raise TypeError(f'Field names must be valid identifiers: {name!r}')
        if keyword.iskeyword(name):
            raise TypeError(f'Field names must not be keywords: {name!r}')
        if name in seen:
            raise TypeError(f'Field name duplicated: {name!r}')
        seen.add(name)
        annotations[name] = tp

    body = dict(namespace or {})
    body.update(defaults)
    body['__annotations__'] = annotations
    cls = type(cls_name, tuple(bases or []), body)
    cls.__module__ = module or '__main__'
    return dataclass(cls, **options)


def replace(obj, /, **changes):
    if not _is_dataclass_instance(obj):
        raise TypeError("replace() should be called on dataclass instances")
    for f in getattr(obj, _FIELDS).values():
        if f._field_type is _FIELD_CLASSVAR:
            continue
        if not f.init:
            if f.name in changes:
                raise ValueError(f'field {f.name} is declared with init=False, '
                                 + 'it cannot be specified with replace()')
            continue
        if f.name not in changes:
            if f._field_type is _FIELD_INITVAR and f.default is MISSING:
                raise ValueError(f"InitVar {f.name!r} must be specified with replace()")
            changes[f.name] = getattr(obj, f.name)
    return type(obj)(**changes)
