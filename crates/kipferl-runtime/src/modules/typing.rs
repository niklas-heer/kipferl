use super::py_api::{self, bind, callback};
use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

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
    __slots__ = ("__forward_arg__", "__forward_code__", "__forward_module__")

    def __init__(self, arg, is_argument=True, module=None, *, is_class=False):
        if not isinstance(arg, str):
            raise TypeError("Forward reference must be a string -- got %r" % (arg,))
        try:
            code = compile("(" + arg[1:] + ")[0]" if arg[:1] == "*" else arg, "<string>", "eval")
        except SyntaxError:
            raise SyntaxError("Forward reference must be an expression -- got %r" % (arg,))
        self.__forward_arg__ = arg
        self.__forward_code__ = code
        self.__forward_module__ = module

    def __eq__(self, other):
        if not isinstance(other, ForwardRef):
            return NotImplemented
        return (self.__forward_arg__ == other.__forward_arg__
                and self.__forward_module__ == other.__forward_module__)

    def __hash__(self):
        return hash((self.__forward_arg__, self.__forward_module__))

    def __repr__(self):
        module = ", module=%r" % self.__forward_module__ if self.__forward_module__ else ""
        return "ForwardRef(%r%s)" % (self.__forward_arg__, module)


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

    def __reduce__(self):
        return self._name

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

    def __reduce__(self):
        import operator
        args = get_args(self)
        if len(args) == 1 and not isinstance(args[0], tuple):
            args = args[0]
        return operator.getitem, (self._form, args)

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
        elif isinstance(value, ForwardRef):
            value = eval(value.__forward_code__, namespace)
        hints[name] = value
    return hints


def get_type_hints(obj, globalns=None, localns=None, include_extras=False):
    if getattr(obj, "__no_type_check__", None):
        return {}
    if not hasattr(obj, "__annotations__"):
        raise TypeError("%r is not a module, class, method, or function." % (obj,))
    module = sys.modules.get(obj.__name__ if isinstance(obj, type(sys)) else obj.__module__)
    namespace = dict(getattr(module, "__dict__", {}) if globalns is None else globalns)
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


def _module_of_caller():
    # A pickle has the name of a type variable and of the module that made it.
    import sys
    try:
        return sys._getframe(2).f_globals.get("__name__", "__main__")
    except (AttributeError, ValueError):
        return None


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
        self.__module__ = _module_of_caller()

    def __reduce__(self):
        return self.__name__

    def __repr__(self):
        if self.__infer_variance__:
            return self.__name__
        return ("+" if self.__covariant__ else "-" if self.__contravariant__ else "~") + self.__name__


class ParamSpec(_InUnions):
    def __init__(self, name, *, bound=None):
        self.__name__ = name
        self.__module__ = _module_of_caller()

    def __reduce__(self):
        return self.__name__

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
        self.__module__ = _module_of_caller()

    def __reduce__(self):
        return self.__name__

    def __iter__(self):
        yield self

    def __repr__(self):
        return self.__name__


class TypeAliasType(_InUnions):
    def __init__(self, name, value, *, type_params=()):
        self.__name__ = name
        self._evaluate = lambda: value
        self.__type_params__ = type_params
        self.__module__ = _module_of_caller()

    def __reduce__(self):
        return self.__name__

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


def _typed_dict_member(value, module):
    if value is None:
        return type(None)
    if isinstance(value, str):
        value = ForwardRef(value, module=module)
        return value
    if type(value) is tuple:
        raise TypeError("TypedDict('Name', {f0: t0, f1: t1, ...}); each t must be a type"
                        " Got %.100r." % (value,))
    return value


class TypedDict(dict):
    # `TypedDict("Name", {...})` makes a class, and such a class makes plain dictionaries
    def __new__(cls, *args, **kwargs):
        if cls is not TypedDict:
            return dict(*args, **kwargs)
        if not args:
            raise TypeError("TypedDict() missing 1 required positional argument: 'typename'")
        if len(args) > 2:
            raise TypeError("TypedDict() takes from 1 to 2 positional arguments but %d were given"
                            % len(args))
        total = kwargs.pop("total", True)
        fields = args[1] if len(args) > 1 else None
        if fields is None:
            fields = kwargs
        elif kwargs:
            raise TypeError("TypedDict takes either a dict or keyword arguments, but not both")
        if kwargs:
            import warnings
            warnings.warn("The kwargs-based syntax for TypedDict definitions is deprecated "
                          "in Python 3.11, will be removed in Python 3.13, and may not be "
                          "understood by third-party type checkers.",
                          DeprecationWarning, stacklevel=2)
        from _kipferl_frames import frame
        namespace = {"__annotations__": dict(fields), "__module__": frame(1)[3]}
        return type(args[0], (TypedDict,), namespace, total=total)

    def __init_subclass__(cls, *, total=True):
        bases = cls.__dict__.get("__orig_bases__")
        if bases is None:
            bases = cls.__orig_bases__ = (cls.__base__,)
        own = {name: _typed_dict_member(value, cls.__module__)
               for name, value in cls.__annotations__.items()}
        annotations = {}
        required = set()
        optional = set()
        for base in bases:
            if not isinstance(base, type) or base is TypedDict or not issubclass(base, TypedDict):
                continue
            annotations.update(base.__annotations__)
            required = (required | base.__required_keys__) - base.__optional_keys__
            optional = (optional - base.__required_keys__) | base.__optional_keys__
        annotations.update(own)
        for name, value in own.items():
            if get_origin(value) is Annotated:
                value = get_args(value)[0]
            if value is Required or value is not NotRequired and total:
                required.add(name)
                optional.discard(name)
            else:
                optional.add(name)
                required.discard(name)
        cls.__annotations__ = annotations
        cls.__required_keys__ = frozenset(required)
        cls.__optional_keys__ = frozenset(optional)
        cls.__total__ = total

    # the engine calls this for a class that names several TypedDict classes as its bases
    def _kipferl_combine_bases(cls, bases):
        cls.__orig_bases__ = bases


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
    def __new__(cls, *args, **kwargs):
        if not args:
            raise TypeError("NamedTuple() missing 1 required positional argument: 'typename'")
        if len(args) > 2:
            raise TypeError("NamedTuple() takes from 1 to 2 positional arguments but %d were given"
                            % len(args))
        typename = args[0]
        fields = args[1] if len(args) > 1 else None
        if fields is None:
            fields = kwargs.items()
        elif kwargs:
            raise TypeError("Either list of fields or keywords can be provided to NamedTuple, not both")
        from _kipferl_frames import frame
        fields = list(fields)
        namespace = {"__annotations__": dict(fields), "__module__": frame(1)[3]}
        if len(namespace["__annotations__"]) < len(fields):
            import collections
            collections.namedtuple(typename, [name for name, _ in fields])
        return type(typename, (NamedTuple,), namespace)

    def __init_subclass__(cls):
        # The class gets the content of a class of collections.namedtuple(). A class that extends
        # it is a normal class.
        if cls.__base__ is not NamedTuple:
            return
        import collections
        own = cls.__dict__
        types = {}
        for name, value in cls.__annotations__.items():
            if type(value) is tuple:
                raise TypeError("field %s annotation must be a type Got %.100r." % (name, value))
            types[name] = ForwardRef(value) if isinstance(value, str) else type(None) if value is None else value
        seen = []
        for name in types:
            if name in own:
                seen.append(name)
            elif seen:
                raise TypeError(
                    "Non-default namedtuple field %s cannot follow default field%s %s"
                    % (name, "s" if len(seen) > 1 else "", ", ".join(seen))
                )
        made = collections.namedtuple(cls.__name__, types, defaults=[own[name] for name in seen],
                                      module=cls.__module__)
        for name in ("__new__", "__init__", "__slots__", "__getnewargs__", "_fields", "_field_defaults",
                     "_field_types", "_make", "_replace", "_asdict", "_source"):
            if name in own:
                raise AttributeError("Cannot overwrite NamedTuple attribute " + name)
        if "__len__" not in NamedTuple.__dict__:
            for name, value in made.__base__.__dict__.items():
                if name not in NamedTuple.__dict__:
                    setattr(NamedTuple, name, value)
        for name, value in made.__dict__.items():
            if name in types or name not in own or name == "__doc__" and cls.__doc__ is None:
                setattr(cls, name, value)
        cls.__annotations__ = types
        cls.__orig_bases__ = (NamedTuple,)


_kipferl_holds(NamedTuple, tuple)  # for isinstance() and `match`


def final(f):
    try:
        f.__final__ = True
    except (AttributeError, TypeError):
        pass
    return f


def override(method, /):
    try:
        method.__override__ = True
    except (AttributeError, TypeError):
        pass
    return method


def no_type_check(arg):
    if isinstance(arg, type):
        for value in list(arg.__dict__.values()):
            value = getattr(value, "__func__", value)
            name = getattr(value, "__qualname__", None)
            if (name is None or name != "%s.%s" % (arg.__qualname__, value.__name__)
                    or getattr(value, "__module__", None) != arg.__module__):
                continue
            if isinstance(value, type):
                no_type_check(value)
            elif isinstance(value, type(no_type_check)):
                value.__no_type_check__ = True
    try:
        arg.__no_type_check__ = True
    except (AttributeError, TypeError):
        pass
    return arg


def _overload_dummy(*args, **kwds):
    raise NotImplementedError(
        "You should not call an overloaded function. "
        "A series of @overload-decorated functions "
        "outside a stub module should always be followed "
        "by an implementation that is not @overload-ed.")


def overload(func):
    return _overload_dummy


_NOT_MEMBERS = ("__orig_class__", "__dict__", "__doc__", "__class_getitem__", "__orig_bases__",
                "__protocol_attrs__", "__weakref__", "_is_protocol", "__annotations__",
                "__module__", "__qualname__", "_is_runtime_protocol", "__new__", "__slots__",
                "__non_callable_proto_members__", "__subclasshook__", "__type_params__",
                "__init__", "__parameters__", "__abstractmethods__")


def _protocol_members(cls):
    members = set()
    for base in cls.__mro__:
        if base is Protocol:
            break
        members.update(base.__dict__)
        members.update(base.__annotations__)
    return members.difference(_NOT_MEMBERS)


def runtime_checkable(cls):
    if not isinstance(cls, type):
        raise TypeError("issubclass() arg 1 must be a class")
    if cls is Protocol or not issubclass(cls, Protocol):
        raise TypeError("@runtime_checkable can be only applied to protocol classes,"
                        " got %r" % cls)
    from abc import _is_runtime_protocol
    cls.__protocol_attrs__ = _protocol_members(cls)
    cls.__non_callable_proto_members__ = {name for name in cls.__protocol_attrs__
                                          if not callable(getattr(cls, name, None))}
    cls._is_runtime_protocol = True
    _is_runtime_protocol(cls)
    return cls


# `isinstance()` and `issubclass()` call this for the classes that `runtime_checkable` marked.
# The first one passes the object too, because its attributes count.
def _protocol_check(cls, other, *value):
    data = cls.__non_callable_proto_members__
    if data and not value:
        raise TypeError("Protocols with non-method members don't support issubclass()")
    own = {}
    if value:
        # like inspect.getattr_static(), which calls no code of the object
        try:
            own = object.__getattribute__(value[0], "__dict__")
        except AttributeError:
            pass
    for name in cls.__protocol_attrs__:
        for base in other.__mro__:
            if name in base.__dict__:
                found = base.__dict__[name] is not None or name in data
                break
            if name in getattr(base, "__annotations__", ()) and issubclass(other, Protocol):
                found = True
                break
        else:
            found = False
        if name in own:
            found = own[name] is not None or name in data
        if not found:
            return False
    return True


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
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    if let Some(typing) = py_api::module(c"typing") {
        bind(typing, c"cast(typ, val)", cast);
    }
    assert!(
        execute_inline_module!(module, "inline/typing.rs#SOURCE", SOURCE),
        "embedded typing compatibility layer failed"
    );
}

callback!(cast, |arguments| Ok(arguments.get(1)?.to_py()));
