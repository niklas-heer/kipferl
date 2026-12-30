"""Why a combination of the matrix differs from CPython.

One cause explains thousands of combinations, so a person reads causes and not combinations.
A rule looks at one difference and says whether it belongs to the cause. The first rule that
says yes wins, therefore the narrow rules stand before the wide ones. A difference that no rule
knows is reported as "not explained yet": it is new, and somebody has to look at it.

A rule never makes a difference disappear. It only gives it a name.
"""

import re
from typing import Callable, NamedTuple

from .matrix_values import EXAMPLES

COMMON, SOMETIMES, RARE = "common", "sometimes", "rare"
LIKELY = (COMMON, SOMETIMES, RARE)
NEW = "new"


class Difference(NamedTuple):
    """One combination: the construct, its values, and the two answers in readable form."""

    template: str
    labels: tuple[str, ...]
    kind: str
    python: str
    kipferl: str


class Cause(NamedTuple):
    key: str
    likely: str
    about: str
    cases: tuple[str, ...]
    match: Callable[[Difference], object]


def _says(pattern: str) -> Callable[[Difference], object]:
    """Kipferl's answer has this text."""
    search = re.compile(pattern).search
    return lambda d: search(d.kipferl)


def _python(pattern: str) -> Callable[[Difference], object]:
    search = re.compile(pattern).search
    return lambda d: search(d.python)


def _form(pattern: str) -> Callable[[Difference], object]:
    search = re.compile(pattern).search
    return lambda d: search(d.template)


def _value(pattern: str) -> Callable[[Difference], object]:
    search = re.compile(pattern).search
    return lambda d: any(search(label) for label in d.labels)


def _call(pattern: str) -> Callable[[Difference], object]:
    """One of the whole calls in matrix_values.CALLS."""
    search = re.compile(pattern).search
    return lambda d: d.template == "CALL" and search(d.labels[0])


def _all(*rules: Callable[[Difference], object]) -> Callable[[Difference], object]:
    return lambda d: all(rule(d) for rule in rules)


def _any(*rules: Callable[[Difference], object]) -> Callable[[Difference], object]:
    return lambda d: any(rule(d) for rule in rules)


VIEW = r"\{.*\}\.(keys|values|items)\(\)$"

CAUSES = (
    Cause("crash", COMMON, "the program dies or hangs", (), lambda d: d.kind == "dies"),
    Cause("big-int", COMMON, "an int has at most 64 bits, a larger result raises OverflowError",
          ("language/big_integers",), _says(r"beyond 64 bits|fit in a 64-bit int")),
    Cause("subclass-of-built-in", COMMON, "a class cannot extend int, str, list or tuple",
          ("builtins/subclass_list", "enum/mixed_in_types", "collections/namedtuple_is_tuple"),
          _says("is not an acceptable base type")),
    Cause("async", COMMON, "async def and await are not supported", ("language/async_function",),
          _says("'(async def|await)' is not supported")),
    Cause("except-star", SOMETIMES, "except* and ExceptionGroup are not supported", (),
          _says(r"'except\*' is not supported|'ExceptionGroup'")),
    Cause("several-bases", COMMON, "a class has only one base class", ("builtins/class_several_bases",),
          lambda d: d.labels == ("class with bases",)),
    Cause("memoryview", RARE, "memoryview is missing", (), _says("'memoryview' is not defined")),
    Cause("metaclass", SOMETIMES, "metaclasses are not supported", ("builtins/class_metaclass",),
          _says("does not support metaclasses")),
    Cause("bool-methods", RARE, "True and False lack the methods of int, such as to_bytes and bit_length",
          (), _says("^EAttributeError 'bool' object has no attribute '")),
    Cause("number-methods", SOMETIMES,
          "int lacks real, imag, numerator, denominator, is_integer, as_integer_ratio and conjugate; float lacks real, "
          "imag, as_integer_ratio, conjugate, hex and fromhex", (),
          _any(_says("'(int|float|type)' object has no attribute '(hex|fromhex|as_integer_ratio|conjugate|is_integer|"
                     "real|imag|numerator|denominator)'"), lambda d: d.labels == ("attribute",))),
    Cause("exception-context", SOMETIMES, "an exception raised while another one is handled has no __context__", (),
          lambda d: d.labels == ("except in except",)),
    Cause("type-parameters", RARE, "functions and classes have no __type_params__", (),
          lambda d: d.template == "program" and "with type parameters" in d.labels[0]),
    Cause("empty-annotations", RARE, "__annotations__ is missing if no plain name has an annotation", (),
          lambda d: d.labels == ("annotation of an attribute",)),
    Cause("accepts-wrong-syntax", RARE,
          "some programs run that CPython refuses, for example := without parentheses as a dict key", (),
          lambda d: d.kind == "accepts" and "SyntaxError" in d.python),
    Cause("named-subject", RARE, "match value := 5: needs parentheses around the :=", (),
          _form("^place: subject")),
    Cause("yield-in-annotation", RARE, "a yield in the annotation of a local variable makes no generator", (),
          _form("^place: annotation")),
    Cause("slice-indices", RARE, "a slice has no indices() method", (),
          _says("'slice' object has no attribute 'indices'")),
    Cause("exception-notes", SOMETIMES, "exceptions lack add_note() and with_traceback()", (),
          _says("no attribute '(add_note|with_traceback)'")),
    Cause("property-options", COMMON,
          "property() takes no deleter, doc text or keywords, and @x.deleter and @x.getter are missing",
          (), _any(_form(r"^property\("), _says("'property' object has no attribute"))),
    Cause("type-three-arguments", SOMETIMES, "type(name, bases, names) does not create a class", (),
          _any(_form(r"^type\('T'"), _call(r"^type\('T'"))),
    Cause("ord-of-bytes", SOMETIMES, "ord(b'a') raises TypeError", (), _call(r"^ord\(b")),
    Cause("staticmethod-call", SOMETIMES, "a staticmethod object cannot be called directly", (),
          _call("^staticmethod")),
    Cause("none-type-call", RARE, "type(None)() raises TypeError", (), _call(r"^type\(None\)\(\)")),
    Cause("super-of-class", RARE, "super(Class) with one argument raises TypeError", (), _call(r"^super\(Plain\)")),
    Cause("none-or-class", COMMON, "None | int raises TypeError, only int | None works", (),
          _all(_form(r"x \|=? y"), _says(r"for \|: 'NoneType' and 'type'"))),
    Cause("union-type", COMMON, "int | str gives the class int, so isinstance('a', int | str) is False", (),
          _all(_form(r"x \|=? y|isinstance\(x, int \|"), lambda d: d.kind == "value", _says("class (int|Plain)|bool False"))),
    Cause("keywords", COMMON, "str(data, encoding='utf-8') and round(number=...) take no keywords", (),
          _says("does not accept keyword")),
    Cause("class-or-anything", RARE, "int | value accepts every value instead of raising TypeError", (),
          _all(_form(r"x \|=? y"), _python("for \\|=?: '(type|[A-Za-z_]+)' and"), _value("^(int|Plain)$"))),
    Cause("index-objects", SOMETIMES,
          "bin(), hex() and chr() refuse True, False and objects with __index__", (),
          _says("expected 'int', got '(bool|Only\\d+)'")),
    Cause("slice-as-key", RARE, "a slice cannot be hashed, so it cannot be a key of a dict", (),
          _any(_says("unhashable type: 'slice'"), _all(_form("^place: (subscript of dict|two subscripts)"), _value("^Slice$")))),
    Cause("method-as-key", COMMON, "a bound method cannot be hashed, so it cannot be in a set or a key of a dict",
          (), _says("unhashable type: '(boundmethod|nativefunc)'")),
    Cause("empty-pop", RARE, "pop() of an empty dict hashes the key, CPython does not", (),
          _all(_form(r"\.pop\("), _says("unhashable"))),
    Cause("late-error", COMMON,
          "zip() and enumerate() of a value that is not iterable raise TypeError only in the loop and not in the call",
          (), lambda d: d.kind == "later" and re.match("zip|enumerate|map|filter", d.template)),
    Cause("enumerate-start", RARE, "enumerate() accepts a start that is not an int", (),
          _all(_any(_form("enumerate"), _call("^enumerate")), lambda d: d.kind in ("accepts", "value"))),
    Cause("iter-with-stop", COMMON, "iter(function, stop) with two arguments raises TypeError", (),
          _any(_form(r"^iter\(x, y"), _call(r"^iter\(.+, "))),
    Cause("dict-views", COMMON,
          "keys(), values() and items() give an iterator: it is empty after the first loop, "
          "prints as <dict_iterator>, and has no ==, &, | or -",
          ("builtins/dict_views_twice", "builtins/dict_views_live", "builtins/dict_views_as_sets"),
          _any(_value(VIEW), _says("dict_iterator' (object|and)|and 'dict_iterator'"))),
    Cause("iterator-types", RARE,
          "zip, map, filter, enumerate, reversed and iter give a generator: "
          "type() and repr() show another name", (),
          _any(lambda d: d.kind == "type" and re.search("generator|iterator", d.kipferl),
               _says("'generator'|<generator object|<dict_iterator"))),
    Cause("function-repr", RARE, "built-in functions and bound methods print as <nativefunc object>", (),
          _says("nativefunc|boundmethod")),
    Cause("ellipsis-repr", RARE, "repr(...) gives ... instead of Ellipsis", (),
          _all(_python("Ellipsis"), _says(r"\.\.\."))),
    Cause("object-repr", COMMON, "the default repr of an object lacks the module: <Plain object> instead of "
          "<__main__.Plain object>", (), _all(_python("<__main__"), _says("object at 0x"))),
    Cause("classmethod-object", RARE, "classmethod(function) gives a function instead of a classmethod object",
          (), _any(_form("classmethod"), _call("^classmethod"))),
    Cause("format-of-objects", SOMETIMES,
          "f'{value:>8}' of None, a list or an object formats the text; CPython raises TypeError", (),
          _python("__format__")),
    Cause("type-of-argument", RARE,
          "a wrong argument type raises another exception or none, for example None as an encoding", (),
          _any(_python("argument '(encoding|errors|byteorder)' must be str|given by name"),
               _form(r"from_bytes|to_bytes|\.hex\("), _python("second arg can't be a string"),
               _python("first argument must be a string or a number, not"))),
    Cause("empty-codec", RARE, "an unknown encoding or error handler is reported even when nothing uses it", (),
          _says("unknown (encoding|error handler)")),
    Cause("attribute-hooks", SOMETIMES,
          "__getattribute__, __setattr__ and __delattr__ of a class are never called",
          ("builtins/getattribute_override", "builtins/setattr_override", "builtins/delattr_override"),
          _all(_value("^<__(getattribute|setattr|delattr)__"), _form(r"attr|__class__"))),
    Cause("attribute-error-type", RARE,
          "setting an attribute on a value of a built-in type raises TypeError instead of AttributeError, "
          "or works for complex and for classes", (), _any(_form(r"x\.attr"), _call("^setattr"))),
    Cause("class-subscript", RARE, "Class[0] gives the class for every class instead of raising TypeError", (),
          _any(_all(_value("^(int|Plain)$"), _any(_python("is not subscriptable|requires a mapping"),
                                                  _python("not all arguments converted"))),
               _all(_form("^place: subscript of$"), _value("^class ")))),
    Cause("positional-sort-key", RARE, "sort(None) and sorted(values, None) accept a positional argument", (),
          _any(_form(r"\.sort\(y"), _call(r"^sorted\("))),
    Cause("get-without-key", RARE, "{}.get() without a key gives None", (), _form(r"\.get\(\)")),
    Cause("memory-error", RARE, "a result that is far too large raises ValueError instead of MemoryError", (),
          _any(_python("MemoryError|too long|too large"), _says("MemoryError"))),
    Cause("complex-arithmetic", RARE,
          "a complex number does not divide or raise real numbers, does not mix with bool, "
          "and complex() ignores __complex__ and imag=", (),
          _any(_value(r"^\(1\+2j\)$"), _form(r"^complex|^pow\("), _value(r"^complex|__complex__"))),
    Cause("root-of-negative", SOMETIMES, "a negative number to a fractional power raises ValueError, "
          "CPython gives a complex number", (), _says("negative number cannot be raised")),
    Cause("reflected-with-bytes", SOMETIMES,
          "bytes and list with +, * or == do not ask __radd__, __rmul__ or __eq__ of the other object", (),
          _value(r"^Full\(\)$")),
    Cause("slice-order", RARE, "two slices cannot be ordered with <", (), _value("^slice")),
    Cause("index-times-sequence", RARE, "an object with __index__ times a str works", (),
          _all(_value("__index__"), _form(r"\*"))),
    Cause("bytes-of-sequence", RARE, "bytes() and join() do not read an object with only __getitem__", (),
          _all(_value("__getitem__"), _form(r"bytes\(|join"))),
    Cause("hash-of-minus-one", RARE, "hash(-1) is -1, CPython gives -2", (), _call(r"^hash\(-1\)")),
    Cause("base-that-is-no-class", RARE,
          "class C(value) with a value that is no class: __mro_entries__ is ignored, the exception differs", (),
          _form(r"^class C\(x\)")),
    Cause("trunc", RARE, "int() ignores __trunc__", (), _value("__trunc__")),
    Cause("instance-check", RARE, "__instancecheck__ and __subclasscheck__ are ignored", (),
          _value("__(instance|subclass)check__")),
    Cause("empty-issubclass", RARE, "issubclass(value, ()) raises TypeError instead of giving False", (),
          _form("^issubclass")),
    Cause("format-index-error", RARE, "'{0[0]}'.format(5) raises AttributeError instead of TypeError", (),
          _form(r"\{0\[0\]\}")),
    Cause("missing-item-method", RARE,
          "an object without __setitem__ or __delitem__ raises TypeError, CPython AttributeError", (),
          _any(_python("^EAttributeError __(set|del)item__"))),
    Cause("bytearray-step", RARE, "values are checked before the step of a slice of a bytearray", (),
          _all(_value("bytearray"), _python("slice step cannot be zero"))),
)

_EXAMPLES = {code: key for key, code in EXAMPLES.items()}
_KNOWN = {cause.key: cause for cause in CAUSES}


def cause_of(difference: Difference) -> str:
    if difference.template == "CALL" and difference.labels[0] in _EXAMPLES and difference.kind != "dies":
        return _EXAMPLES[difference.labels[0]]
    for cause in CAUSES:
        if cause.match(difference):
            return cause.key
    return NEW


def cause(key: str) -> Cause | None:
    return _KNOWN.get(key)
