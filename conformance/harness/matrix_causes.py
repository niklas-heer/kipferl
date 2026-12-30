"""Why a combination of the matrix differs from CPython.

One cause explains thousands of combinations, so a person reads causes and not combinations.
A rule looks at one difference and says whether it belongs to the cause. The first rule that
says yes wins, therefore the narrow rules stand before the wide ones. A difference that no rule
knows is reported as "not explained yet": it is new, and somebody has to look at it.

A rule never makes a difference disappear. It only gives it a name.
"""

import re
from typing import Callable, NamedTuple

from .compare import ACCEPTS, ERROR, RESULT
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
    hook: str = ""  # a special method that tells the same in hook_checks.py, so the list of differences has it only once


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


CAUSES = (
    Cause("crash", COMMON, "the program dies or hangs", (), lambda d: d.kind == "dies"),
    Cause("format-index-error", RARE, "'{0[0]}'.format(5) raises AttributeError instead of TypeError", (),
          _all(_form(r"\{0\[0\]\}"), _says("__getitem__"))),
    Cause("big-int", COMMON, "an int has at most 64 bits, a larger result raises OverflowError",
          ("language/big_integers",), _says(r"beyond 64 bits|fit in a 64-bit int")),
    Cause("subclass-of-built-in", COMMON, "a class cannot extend int, float, complex, str, bytes, list, tuple or type",
          ("builtins/subclass_list", "enum/mixed_in_types"), _says("is not an acceptable base type")),
    Cause("async", COMMON, "async def and await are not supported", ("language/async_function",),
          _says("'(async def|await)' is not supported|'(aiter|anext)' is not defined")),
    Cause("except-star", SOMETIMES, "except* and ExceptionGroup are not supported", (),
          _says(r"'except\*' is not supported|'(Base)?ExceptionGroup'")),
    Cause("several-bases", COMMON, "a class has only one base class", ("builtins/class_several_bases",),
          lambda d: d.labels == ("class with bases",)),
    Cause("memoryview", RARE, "memoryview is missing", (), _says("'memoryview' is not defined"), "__buffer__"),
    Cause("metaclass", SOMETIMES, "metaclasses are not supported", ("builtins/class_metaclass",),
          _says("does not support metaclasses")),
    Cause("type-parameters", RARE, "functions and classes have no __type_params__", (),
          lambda d: d.template == "program" and "with type parameters" in d.labels[0]),
    Cause("empty-annotations", RARE, "`__annotations__` is missing if only attributes have an annotation, such as `point.x: int = 1`",
          (), lambda d: d.labels == ("annotation of an attribute",)),
    Cause("accepts-wrong-syntax", RARE,
          "some programs run that CPython refuses, for example := without parentheses in a slice", (),
          lambda d: d.kind == "accepts" and "SyntaxError" in d.python),
    Cause("yield-in-annotation", RARE, "a yield in the annotation of a local variable makes no generator", (),
          _form("^place: annotation")),
    Cause("slice-indices", RARE, "a slice has no indices() method", (),
          _says("'slice' object has no attribute 'indices'")),
    Cause("none-type-call", RARE, "type(None)() raises TypeError", (), _call(r"^type\(None\)\(\)")),
    Cause("slice-as-key", RARE, "a slice cannot be hashed, so it cannot be a key of a dict", (),
          _any(_says("unhashable type: 'slice'"), _all(_form("^place: (subscript of dict|two subscripts)"), _value("^Slice$")))),
    Cause("empty-pop", RARE, "pop() of an empty dict hashes the key, CPython does not", (),
          _all(_form(r"\.pop\("), _says("unhashable"))),
    Cause("view-mapping", RARE, "keys(), values() and items() have no attribute mapping", (), _form(r"^x\.mapping")),
    Cause("iterator-types", RARE,
          "the type of an iterator has another name: zip, map, filter and enumerate give a generator, and reversed "
          "often gives a list_iterator", (),
          _any(lambda d: d.kind == "type" and re.search("generator|iterator", d.kipferl),
               _says("'generator'|<generator object|<dict_iterator"))),
    Cause("classmethod-object", RARE,
          "a classmethod or staticmethod object has every attribute of the object inside", (),
          _any(_form("^(class|static)method"), _call("^hasattr.(class|static)method"))),
    Cause("bytes-of-sequence", RARE,
          "`bytes()`, `bytearray()`, `b''.join()` and `int.from_bytes()` refuse an object with only `__getitem__`", (),
          _all(_value("__getitem__"), _form(r"bytes\(|bytearray\(|join"))),
    Cause("type-of-argument", RARE,
          "None as an encoding or separator of bytes counts as no argument, or raises another exception", (),
          _any(_python("argument '(encoding|errors|byteorder)' must be str|given by name"),
               _form(r"to_bytes|\.hex\("))),
    Cause("empty-codec", RARE,
          "an unknown error handler raises LookupError when no character is wrong, and an unknown encoding when empty bytes are decoded",
          (), _says("unknown (encoding|error handler)")),
    Cause("attribute-of-bytearray", RARE,
          "an attribute can be set on a bytearray, and deleting one of a built-in class raises AttributeError instead of TypeError",
          (), _form(r"x\.attr")),
    Cause("class-subscript", RARE, "Class[0] gives the class for every class instead of raising TypeError", (),
          _any(_all(_value("^(int|Plain)$"), _any(_python("is not subscriptable|requires a mapping"),
                                                  _python("not all arguments converted"))),
               _all(_form("^place: subscript of$"), _value("^class ")))),
    Cause("dir-in-comprehension", RARE, "dir() in a comprehension does not list the loop variable", (), _call(r"\[dir\(\) for")),
    Cause("compile-flags", RARE, "compile() refuses flags and _feature_version, so it cannot give a syntax tree", (),
          _says("flags are not supported|_feature_version")),
    Cause("code-fields", RARE, "a function has no __code__, and a compiled program has no co_filename", (),
          _says("no attribute '(__code__|co_filename)'")),
    Cause("breakpoint-hook", RARE, "sys.breakpointhook is missing, so nothing can replace the debugger", (), _says("'breakpointhook'")),
    Cause("globals-type", RARE, "globals() is a namedict and not a dict", ("builtins/globals_is_a_dict",), _call(r"^type\(globals\(\)\)")),
    Cause("positional-sort-key", RARE, "sort(None) and sorted(values, None) accept a positional argument", (),
          _any(_form(r"\.sort\(y"), _call(r"^sorted\("))),
    Cause("memory-error", RARE, "a result that is far too large raises ValueError instead of MemoryError", (),
          _any(_python("MemoryError|too long|too large"), _says("MemoryError"))),
    Cause("base-that-is-no-class", RARE,
          "class C(value) with a value that is no class: __mro_entries__ is ignored, the exception differs", (),
          _form(r"^class C\(x\)"), "__mro_entries__"),
    Cause("slice-order", RARE, "two slices cannot be ordered with <", (), _value("^slice")),
    Cause("index-times-sequence", RARE, "`n *= 'text'` works for an object n with `__index__`", (),
          _all(_value("__index__"), _form(r"\*"))),
    Cause("hash-of-minus-one", RARE, "hash(-1) is -1, CPython gives -2", ("builtins/hash_of_minus_one",), _call(r"^hash\(-1\)")),
    Cause("trunc", RARE, "int() ignores __trunc__", (), _value("__trunc__"), "__trunc__"),
    Cause("instance-check", RARE, "__instancecheck__ and __subclasscheck__ are ignored", (),
          _value("__(instance|subclass)check__"), "__instancecheck__"),
    Cause("empty-issubclass", RARE, "issubclass(5, ()) raises TypeError instead of giving False", (),
          _form("^issubclass")),
    Cause("missing-item-method", RARE,
          "an object with only one of __setitem__ and __delitem__ raises TypeError for the other, CPython AttributeError", (),
          _any(_python("^EAttributeError __(set|del)item__"))),
    Cause("bytearray-step", RARE, "`data[::0] = 7` of a bytearray raises TypeError for the value, CPython ValueError for the step", (),
          _all(_value("bytearray"), _python("slice step cannot be zero"))),
)

_EXAMPLES = {code: key for key, codes in EXAMPLES.items() for code in codes}
_KNOWN = {cause.key: cause for cause in CAUSES}


def cause_of(difference: Difference) -> str:
    if difference.template == "CALL" and difference.labels[0] in _EXAMPLES and difference.kind != "dies":
        return _EXAMPLES[difference.labels[0]]
    for cause in CAUSES:
        if cause.match(difference):
            return cause.key
    return NEW


THEN = re.compile(r"(?:program: )?(.*?)(?:, )?then \w+$")


def effect_of(difference: Difference) -> str:
    """What the difference does to a program that works under CPython."""
    if difference.kind == "accepts":
        return ACCEPTS
    if difference.kind == "type":
        return RESULT
    if difference.kind != "value":
        return ERROR
    # A program of the matrix shows its log, and then the exception that ended it.
    theirs, ours = THEN.match(difference.python), THEN.match(difference.kipferl)
    if ours:
        return ERROR if difference.python.removeprefix("program: ").startswith(ours[1]) else RESULT
    return ACCEPTS if theirs and difference.kipferl.removeprefix("program: ").startswith(theirs[1]) else RESULT


def cause(key: str) -> Cause | None:
    return _KNOWN.get(key)
