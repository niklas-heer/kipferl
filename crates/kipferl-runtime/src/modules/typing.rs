use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, Value, execute_inline_module,
    return_value, type_error,
};

const FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        name: c"cast",
        callback: cast,
    },
    NativeFunction {
        name: c"overload",
        callback: identity,
    },
    NativeFunction {
        name: c"final",
        callback: identity,
    },
    NativeFunction {
        name: c"override",
        callback: identity,
    },
    NativeFunction {
        name: c"no_type_check",
        callback: identity,
    },
    NativeFunction {
        name: c"runtime_checkable",
        callback: identity,
    },
];

/// The engine allows `Generic` and `Protocol` next to another base class because of the marker.
///
/// Subscription of `Union`, `Optional`, `Literal` and `Annotated` gives an object with `__args__`,
/// that of the other special forms returns the form itself. `NamedTuple`, `TypedDict` and `NewType`
/// cover their common uses; `NamedTuple` instances are not tuples and their fields stay assignable.
#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r#"
# classes, so that programs can derive from them
def _new_alias(cls, *args, **kwargs):
    name = cls.__name__
    if cls is globals().get(name):
        raise TypeError(f"Type {name} cannot be instantiated; use {name.lower()}() instead")
    return object.__new__(cls)


class List:
    __new__ = _new_alias


class Dict:
    __new__ = _new_alias


class Set:
    __new__ = _new_alias


class FrozenSet:
    __new__ = _new_alias


class Tuple:
    __new__ = _new_alias


class Type:
    __new__ = _new_alias


class Callable:
    __new__ = _new_alias


class Generic:
    _kipferl_typing_marker = True


class Protocol:
    _kipferl_typing_marker = True


class Sequence:
    __new__ = _new_alias


class MutableSequence:
    __new__ = _new_alias


class Mapping:
    __new__ = _new_alias


class MutableMapping:
    __new__ = _new_alias


class Iterable:
    __new__ = _new_alias


class Iterator:
    __new__ = _new_alias


class Generator:
    __new__ = _new_alias


class Reversible:
    __new__ = _new_alias


class Container:
    __new__ = _new_alias


class Collection:
    __new__ = _new_alias


class Hashable:
    __new__ = _new_alias


class Sized:
    __new__ = _new_alias


class Awaitable:
    __new__ = _new_alias


class Coroutine:
    __new__ = _new_alias


class AsyncGenerator:
    __new__ = _new_alias


class AsyncIterator:
    __new__ = _new_alias


class AsyncIterable:
    __new__ = _new_alias


class IO:
    __new__ = _new_alias


class TextIO:
    __new__ = _new_alias


class BinaryIO:
    __new__ = _new_alias


import sys

_union = type(int | str)._from_typing


class ForwardRef:
    def __init__(self, arg):
        self.__forward_arg__ = arg

    def __eq__(self, other):
        if not isinstance(other, ForwardRef):
            return NotImplemented
        return self.__forward_arg__ == other.__forward_arg__

    def __hash__(self):
        return hash(self.__forward_arg__)

    def __repr__(self):
        return "ForwardRef(%r)" % self.__forward_arg__


def _member(value):
    return ForwardRef(value) if isinstance(value, str) else value


class _InUnions:
    def __or__(self, other):
        return _union((self, _member(other)), self is not Any)

    def __ror__(self, other):
        return _union((_member(other), self), self is not Any)


class _SpecialForm(_InUnions):
    def __init__(self, name):
        self._name = name

    def __getitem__(self, parameters):
        if self is Union:
            if parameters == ():
                raise TypeError("Cannot take a Union of no types.")
            if not isinstance(parameters, tuple):
                parameters = (parameters,)
            return _union(tuple([_member(value) for value in parameters]), True)
        if self is Optional:
            if isinstance(parameters, tuple):
                raise TypeError("typing.Optional requires a single type. Got %r." % (parameters,))
            return _union((_member(parameters), None), True)
        if self is Literal or self is Annotated:
            return _FormAlias(self, parameters if isinstance(parameters, tuple) else (parameters,))
        return self

    def __call__(self, *args, **kwargs):
        raise TypeError("Cannot instantiate typing." + self._name)

    def __repr__(self):
        return "typing." + self._name


def _name_of(value):
    if isinstance(value, type):
        if value.__module__ == "builtins":
            return value.__qualname__
        return value.__module__ + "." + value.__qualname__
    return repr(value)


class _FormAlias(_InUnions):
    def __init__(self, form, args):
        self._form = form
        self.__args__ = args
        self.__origin__ = form
        if form is Annotated:
            if len(args) < 2:
                raise TypeError("Annotated[...] should be used with at least two arguments"
                                " (a type and an annotation).")
            self.__origin__ = args[0]
            self.__args__ = args[:1]
            self.__metadata__ = args[1:]

    def __eq__(self, other):
        if not isinstance(other, _FormAlias) or self._form is not other._form:
            return NotImplemented
        return get_args(self) == get_args(other)

    def __hash__(self):
        return hash((self._form._name, get_args(self)))

    def __repr__(self):
        args = get_args(self)
        first = repr(args[0]) if self._form is Literal else _name_of(args[0])
        return "typing.%s[%s]" % (self._form._name, ", ".join([first] + [repr(arg) for arg in args[1:]]))


def get_args(tp):
    if isinstance(tp, _FormAlias) and tp._form is Annotated:
        return (tp.__origin__,) + tp.__metadata__
    if isinstance(tp, (_FormAlias, type(int | str))):
        return tp.__args__
    return ()


def get_origin(tp):
    if isinstance(tp, _FormAlias):
        return tp._form
    if isinstance(tp, type(int | str)):
        return Union if repr(tp).startswith("typing.") else type(tp)
    return None


def _hints_of(obj, namespace):
    hints = {}
    for name, value in obj.__annotations__.items():
        if value is None:
            value = type(None)
        elif isinstance(value, str):
            value = eval(value, namespace)
        hints[name] = value
    return hints


def get_type_hints(obj, globalns=None, localns=None, include_extras=False):
    if not hasattr(obj, "__annotations__"):
        raise TypeError("%r is not a module, class, method, or function." % (obj,))
    module = sys.modules.get(obj.__name__ if isinstance(obj, type(sys)) else obj.__module__)
    namespace = dict(vars(module) if globalns is None and module is not None else globalns or {})
    namespace.update(localns or {})
    if not isinstance(obj, type):
        return _hints_of(obj, namespace)
    classes = [obj]
    while classes[-1].__base__ is not None:
        classes.append(classes[-1].__base__)
    hints = {}
    for cls in reversed(classes):
        hints.update(_hints_of(cls, namespace))
    return hints


class TypeVar(_InUnions):
    def __init__(self, name, *constraints, bound=None, covariant=False, contravariant=False,
                 infer_variance=False):
        if covariant and contravariant:
            raise ValueError("Bivariant types are not supported.")
        if constraints and bound is not None:
            raise TypeError("Constraints cannot be combined with bound=...")
        if len(constraints) == 1:
            raise TypeError("A single constraint is not allowed")
        self.__name__ = name
        self.__constraints__ = constraints
        self.__bound__ = bound
        self.__covariant__ = covariant
        self.__contravariant__ = contravariant
        self.__infer_variance__ = infer_variance

    def __repr__(self):
        if self.__infer_variance__:
            return self.__name__
        return ("+" if self.__covariant__ else "-" if self.__contravariant__ else "~") + self.__name__


class ParamSpec(_InUnions):
    def __init__(self, name, *, bound=None):
        self.__name__ = name

    @property
    def args(self):
        return self

    @property
    def kwargs(self):
        return self

    def __repr__(self):
        return "~" + self.__name__


class TypeVarTuple:
    def __init__(self, name):
        self.__name__ = name

    def __iter__(self):
        yield self

    def __repr__(self):
        return self.__name__


class TypeAliasType(_InUnions):
    def __init__(self, name, value, *, type_params=()):
        self.__name__ = name
        self._evaluate = lambda: value
        self.__type_params__ = type_params

    @property
    def __value__(self):
        return self._evaluate()

    def __getitem__(self, parameters):
        return self

    def __repr__(self):
        return self.__name__


# the compiler calls this for `type Name[T] = value`, whose value is evaluated on demand
def _type_alias(name, evaluate, type_params):
    alias = TypeAliasType(name, None, type_params=type_params)
    alias._evaluate = evaluate
    return alias


def _join_annotations(cls, bases):
    annotations = {}
    for base in bases:
        annotations.update(base.__annotations__)
    annotations.update(cls.__annotations__)
    cls.__annotations__ = annotations


class TypedDict(dict):
    def __init_subclass__(cls, *, total=True):
        _join_annotations(cls, (cls.__base__,))

    # the engine calls this for a class that names several TypedDict classes as its bases
    def _kipferl_combine_bases(cls, bases):
        _join_annotations(cls, bases)


class NewType(_InUnions):
    def __init__(self, name, tp):
        self.__name__ = name
        self.__qualname__ = name
        self.__supertype__ = tp

    def __call__(self, value, /):
        return value

    def __repr__(self):
        return self.__name__


class NamedTuple:
    _kipferl_base = tuple  # for isinstance() and `match`

    def __init__(self, *args, **kwargs):
        fields = self._fields
        if len(args) > len(fields):
            raise TypeError(
                "__new__() takes %d positional arguments but %d were given"
                % (len(fields) + 1, len(args) + 1)
            )
        for index in range(len(fields)):
            name = fields[index]
            if index < len(args):
                if name in kwargs:
                    raise TypeError("got multiple values for argument '%s'" % name)
                value = args[index]
            elif name in kwargs:
                value = kwargs.pop(name)
            elif name in self._field_defaults:
                value = self._field_defaults[name]
            else:
                raise TypeError("__new__() missing required argument: '%s'" % name)
            setattr(self, name, value)
        for name in kwargs:
            raise TypeError("__new__() got an unexpected keyword argument '%s'" % name)

    @property
    def _fields(self):
        # the fields are those of the class that names NamedTuple as its base
        cls = type(self)
        while cls.__base__ is not NamedTuple:
            cls = cls.__base__
        return tuple(cls.__annotations__)

    @property
    def _field_defaults(self):
        defaults = {}
        for name in self._fields:
            if hasattr(type(self), name):
                defaults[name] = getattr(type(self), name)
        return defaults

    def __iter__(self):
        return iter(self._values())

    def __len__(self):
        return len(self._fields)

    def __getitem__(self, index):
        return self._values()[index]

    def __eq__(self, other):
        if isinstance(other, NamedTuple):
            other = other._values()
        return self._values() == other

    def __ne__(self, other):
        return not self == other

    def __lt__(self, other):
        return self._values() < tuple(other)

    def __hash__(self):
        return hash(self._values())

    def __repr__(self):
        parts = []
        for name in self._fields:
            parts.append(name + "=" + repr(getattr(self, name)))
        return type(self).__name__ + "(" + ", ".join(parts) + ")"

    def _values(self):
        return tuple(getattr(self, name) for name in self._fields)

    def _asdict(self):
        return {name: getattr(self, name) for name in self._fields}

    def _replace(self, **changes):
        values = self._asdict()
        values.update(changes)
        return type(self)(**values)


TYPE_CHECKING = False
Any = _SpecialForm("Any")
Optional = _SpecialForm("Optional")
Union = _SpecialForm("Union")
ClassVar = _SpecialForm("ClassVar")
Final = _SpecialForm("Final")
Literal = _SpecialForm("Literal")
Annotated = _SpecialForm("Annotated")
NoReturn = _SpecialForm("NoReturn")
Never = _SpecialForm("Never")
Self = _SpecialForm("Self")
LiteralString = _SpecialForm("LiteralString")
TypeAlias = _SpecialForm("TypeAlias")
Concatenate = _SpecialForm("Concatenate")
Unpack = _SpecialForm("Unpack")
Required = _SpecialForm("Required")
NotRequired = _SpecialForm("NotRequired")
ReadOnly = _SpecialForm("ReadOnly")
TypeGuard = _SpecialForm("TypeGuard")
TypeIs = _SpecialForm("TypeIs")
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"typing",
    kind: NativeModuleKind::Create,
    functions: FUNCTIONS,
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_inline_module!(module, "inline/typing.rs#SOURCE", SOURCE),
        "embedded typing compatibility layer failed"
    );
}

unsafe extern "C" fn cast(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(2, 2) {
        return false;
    }
    let Some(value) = arguments.get(1) else {
        return type_error(c"cast() requires a value");
    };
    return_value(value)
}

unsafe extern "C" fn identity(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(value) = arguments.get(0) else {
        return type_error(c"decorator requires an argument");
    };
    return_value(value)
}
