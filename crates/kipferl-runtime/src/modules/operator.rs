use super::py_api::{self, Obj, Py, bind, builtin, callback};
use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

#[cfg(not(kipferl_precompiled_stdlib))]
const COMPATIBILITY_SOURCE: &str = r#"
from builtins import abs as _abs


def pos(a, /):
    return +a


def abs(a, /):
    return _abs(a)


inv = invert


def is_none(value):
    return value is None


def is_not_none(value):
    return value is not None


def _is_sequence(a):
    return hasattr(type(a), "__getitem__") and not isinstance(a, dict)


def _check_sequences(a, b):
    if isinstance(a, (str, list, tuple, bytes, bytearray)) or _is_sequence(a) and _is_sequence(b):
        return
    raise TypeError("'%s' object can't be concatenated" % type(a).__name__)


def concat(a, b, /):
    _check_sequences(a, b)
    return a + b


def iconcat(a, b, /):
    _check_sequences(a, b)
    a += b
    return a


def _items(a):
    try:
        return iter(a)
    except TypeError:
        raise TypeError("argument of type '%s' is not iterable" % type(a).__name__) from None


def countOf(a, b, /):
    count = 0
    for item in _items(a):
        if item is b or item == b:
            count += 1
    return count


def indexOf(a, b, /):
    position = 0
    for item in _items(a):
        if item is b or item == b:
            return position
        position += 1
    raise ValueError("sequence.index(x): x not in sequence")


def ipow(a, b, /):
    a **= b
    return a


def _one_object(name, args):
    if len(args) != 1:
        raise TypeError("%s expected 1 argument, got %d" % (name, len(args)))
    return args[0]


class itemgetter:
    def __init__(self, *items):
        if not items:
            raise TypeError("itemgetter expected 1 argument, got 0")
        self._items = items
        self._item = items[0]
        self._single = len(items) == 1

    def __call__(self, *args):
        obj = args[0] if len(args) == 1 else _one_object("itemgetter", args)
        if self._single:
            return obj[self._item]
        return tuple([obj[item] for item in self._items])

    def __repr__(self):
        return "operator.itemgetter(%s)" % ", ".join([repr(item) for item in self._items])

    def __reduce__(self):
        return itemgetter, self._items


class attrgetter:
    def __init__(self, *attrs):
        if not attrs:
            raise TypeError("attrgetter expected 1 argument, got 0")
        for attr in attrs:
            if not isinstance(attr, str):
                raise TypeError("attribute name must be a string")
        self._attrs = attrs
        self._paths = [attr.split(".") for attr in attrs]

    def __call__(self, *args):
        obj = args[0] if len(args) == 1 else _one_object("attrgetter", args)
        values = []
        for path in self._paths:
            value = obj
            for name in path:
                value = getattr(value, name)
            values.append(value)
        return values[0] if len(values) == 1 else tuple(values)

    def __repr__(self):
        return "operator.attrgetter(%s)" % ", ".join([repr(attr) for attr in self._attrs])

    def __reduce__(self):
        return attrgetter, self._attrs


class methodcaller:
    def __init__(self, *args, **kwargs):
        if not args:
            raise TypeError("methodcaller needs at least one argument, the method name")
        if not isinstance(args[0], str):
            raise TypeError("method name must be a string")
        self._name = args[0]
        self._args = args[1:]
        self._kwargs = kwargs

    def __call__(self, *args):
        obj = args[0] if len(args) == 1 else _one_object("methodcaller", args)
        return getattr(obj, self._name)(*self._args, **self._kwargs)

    def __repr__(self):
        parts = [repr(self._name)] + [repr(value) for value in self._args]
        parts += ["%s=%r" % item for item in self._kwargs.items()]
        return "operator.methodcaller(%s)" % ", ".join(parts)

    def __reduce__(self):
        if not self._kwargs:
            return methodcaller, (self._name,) + self._args
        from functools import partial
        return partial(methodcaller, self._name, **self._kwargs), self._args


def length_hint(obj, default=0):
    if not isinstance(default, int):
        raise TypeError("'%s' object cannot be interpreted as an integer" % type(default).__name__)
    default = int(default)
    if hasattr(type(obj), "__len__"):
        try:
            return len(obj)
        except TypeError:
            pass
    try:
        hint = _ask_for_hint(obj)
    except TypeError:
        return default
    if hint is NotImplemented:
        return default
    if not isinstance(hint, int):
        raise TypeError("__length_hint__ must be an integer, not %s" % type(hint).__name__)
    if hint < 0:
        raise ValueError("__length_hint__() should return >= 0")
    return int(hint)


def call(obj, /, *args, **kwargs):
    return obj(*args, **kwargs)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"operator",
    kind: NativeModuleKind::ImportAndExtend,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

callback!(index, |arguments| arguments.get(0)?.index().map(Py::Int));

callback!(ask_for_hint, |arguments| {
    let answer = arguments.get(0)?.special(c"__length_hint__", &[])?;
    let missing = || builtin(c"NotImplemented").map_or(Py::None, Obj::to_py);
    Ok(answer.map_or_else(missing, Obj::to_py))
});

fn initialize(module: Value) {
    if let Some(operator) = py_api::module(c"operator") {
        bind(operator, c"index(a, /)", index);
        bind(operator, c"_ask_for_hint(obj)", ask_for_hint);
    }
    assert!(
        execute_inline_module!(
            module,
            "inline/operator.rs#COMPATIBILITY_SOURCE",
            COMPATIBILITY_SOURCE
        ),
        "embedded operator compatibility layer failed"
    );
}
