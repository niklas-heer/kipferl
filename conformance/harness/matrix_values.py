"""What the matrix combines: values, operators, uses and one-method classes. Everything else in matrix.py is derived from CPython.

The text of a value is also its name in status.json, so it has to be short and mean the same to a reader.
"""

BIG = "4611686018427387904"  # 2**62 still fits into 64 bits, 2**70 does not
HUGE = "1180591620717411303424"

# Helpers that the values and the uses mention. They need nothing that a case about them would have to prove first.
CLASSES = '''
class Plain:
    def __init__(self):
        self.attr = 1
    def method(self):
        return "method"

class Full:
    """Answers every operator, from both sides."""
    def __eq__(self, other): return "eq"
    def __ne__(self, other): return "ne"
    def __lt__(self, other): return "lt"
    def __le__(self, other): return "le"
    def __gt__(self, other): return "gt"
    def __ge__(self, other): return "ge"
    def __hash__(self): return 7
@@FULL@@

class Sink:
    """A file for print()."""
    def __init__(self): self.parts = []
    def write(self, text): self.parts.append(text)
    def flush(self): self.parts.append("<flush>")

def func(*items, **named):
    return [list(items), sorted(named.items())]

def gen(*items):
    for item in items:
        yield item
'''

# A runtime may refuse these classes, so each value makes its own.
SUBCLASSES = {"IntSub": "int", "StrSub": "str", "ListSub": "list", "DictSub": "dict", "TupleSub": "tuple"}

BINARY = ["+", "-", "*", "/", "//", "%", "**", "@", "<<", ">>", "&", "|", "^"]
SPECIAL = {"+": "add", "-": "sub", "*": "mul", "/": "truediv", "//": "floordiv", "%": "mod", "**": "pow", "@": "matmul", "<<": "lshift", ">>": "rshift", "&": "and", "|": "or", "^": "xor"}
COMPARE = ["==", "!=", "<", "<=", ">", ">=", "in", "not in", "is", "is not"]
UNARY = ["-x", "+x", "~x", "not x"]

# One or more values of every built-in type. The small ones also serve as second and third arguments.
VALUES = [
    "None", "True", "False", "0", "1", "3", "-2", BIG, "-" + BIG, HUGE, "0.0", "1.5", "-2.0", "float('inf')", "float('nan')", "(1+2j)",
    "''", "'a'", "'abc'", "'7'", "'%s'", "'\\xe9'", "b''", "b'ab'", "b'%d'", "bytearray(b'ab')", "()", "(1,)", "(2, 1)", "('a', 1)", "((1, 2), (3, 4))",
    "[]", "[1]", "[3, 1, 2]", "['b', 'a']", "[[1, 2], [3, 4]]", "{}", "{'a': 1}", "{1: 2, 3: 4}", "set()", "{1}", "{1, 2, 3}", "frozenset()", "frozenset({1, 2})",
    "range(0)", "range(3)", "range(5, 0, -2)", "slice(1, 3)", "slice(None, None, -1)", "{'a': 1}.keys()", "{'a': 1}.values()", "{'a': 1}.items()",
    "memoryview(b'ab')", "iter([1, 2])", "gen(1, 2)", "enumerate('ab')", "zip([1], [2])", "...", "NotImplemented", "func", "len", "'a'.upper", "int", "Plain", "Plain()", "Full()",
    "ValueError('x')", "IntSub(3)", "StrSub('a')", "ListSub([1])", "DictSub(a=1)", "TupleSub((1,))",
]
SMALL = ["None", "True", "0", "1", "-2", BIG, "1.5", "'a'", "'abc'", "b'ab'", "()", "(1,)", "('a', 1)", "[]", "[3, 1, 2]", "{'a': 1}", "{1}", "range(3)", "len", "int", "func"]
TINY = ["None", "0", "1", "-2", "'a'", "b'a'", "(1,)", "[1]", "len"]
INDEXES = ["None", "0", "1", "-1", "-2", "5", "-9", BIG, "True", "1.5", "'a'", "Only.__index__"]
STEPS = ["None", "1", "-1", "2", "0", BIG, "'a'"]
SEQUENCES = ["''", "'abc'", "b'abc'", "bytearray(b'abc')", "()", "(1, 2, 3)", "[]", "[1, 2, 3]", "range(3)", "memoryview(b'abc')", "{'a': 1}", "{1}", "None", "1", "'a'.upper", "iter([1])"]
ASSIGNED = ["None", "7", "'xy'", "b'xy'", "()", "(8, 9)", "[]", "[8, 9]", "[7]", "range(2)", "gen(8, 9)", "{'k': 1}", "{5}", "bytearray(b'xy')"]

# The values that a method is called on.
RECEIVERS = {
    "str": ["''", "'abc'", "'a b,A'"], "bytes": ["b''", "b'a b,A'"], "bytearray": ["bytearray()", "bytearray(b'a b,A')"], "int": ["5", "-3"], "bool": ["True"],
    "float": ["1.5", "-2.0", "float('inf')"], "complex": ["(1+2j)"], "list": ["[]", "[3, 1, 2]", "[1, 'a']"], "tuple": ["()", "(1, 'a', 1)"], "dict": ["{}", "{'a': 1, 'b': 2}"],
    "set": ["set()", "{1}", "{1, 2, 3}"], "frozenset": ["frozenset()", "frozenset({1, 2})"], "range": ["range(0)", "range(1, 9, 3)"], "slice": ["slice(1, 9, 2)"],
    "memoryview": ["memoryview(b'ab')"], "BaseException": ["ValueError('x')"], "dict_keys": ["{'a': 1}.keys()"], "dict_values": ["{'a': 1}.values()"],
    "dict_items": ["{'a': 1}.items()"], "generator": ["gen(1, 2)"], "property": ["property(len)"],
}
CLASS_METHODS = {"int": "int", "bytes": "bytes", "bytearray": "bytearray", "str": "str", "dict": "dict", "float": "float"}

# What a program does with one value, besides operators. Lines after the first belong to a function that ends with a return.
USES = [
    "isinstance(x, int | str)", "isinstance(x, int | None)", "isinstance(x, (int, str))", "isinstance(x, (str, (int, float)))",
    "bool(x)", "len(x)", "iter(x)", "next(x)", "list(x)", "tuple(x)", "set(x)", "dict(x)", "sorted(x)", "reversed(x)", "sum(x)", "min(x)", "max(x)", "any(x)", "all(x)",
    "str(x)", "repr(x)", "ascii(x)", "bytes(x)", "int(x)", "float(x)", "complex(x)", "abs(x)", "round(x)", "round(x, 1)", "type(hash(x))", "bin(x)", "hex(x)", "chr(x)", "ord(x)",
    "divmod(x, 2)", "divmod(7, x)", "pow(x, 2)", "pow(2, x, 5)", "enumerate(x)", "zip(x, x)", "map(str, x)", "filter(None, x)", "range(x)", "slice(x)", "callable(x)", "isinstance(x, int)",
    "isinstance(1, x)", "issubclass(int, x)", "type(x).__name__", "type(x) is type(x)", "x.__class__.__name__", "x == x", "x is x", "x()", "x(1)", "x.attr", "getattr(x, 'attr', 0)", "hasattr(x, 'attr')",
    "x[0]", "x['a']", "x[0:1]", "x[::-1]", "[1, 2, 3][x]", "'abc'[x]", "(1, 2, 3)[x]", "[1, 2, 3][x:]", "{1: 'one'}[x]", "0 in x", "'a' in x", "x in [x]", "x in (1, 2)", "x in {}",
    "f'{x}'", "f'{x!r:>12}'", "f'{x:>8}'", "f'{x:d}'", "f'{x:.2f}'", "'{}'.format(x)", "'{0[0]}'.format(x)", "format(x)", "format(x, '')", "'%s' % x", "'%s' % (x,)", "'%r' % (x,)", "'%d' % (x,)", "'%5.1f' % (x,)", "'%(a)s' % x", "'%s %s' % x",
    "[*x]", "(*x,)", "{*x}", "{**x}", "func(*x)", "func(**x)", "[y for y in x]", "{y for y in x}", "{y: 1 for y in x}", "list(y for y in x)", "[y for y, z in x]", "x and 1", "x or 1", "1 if x else 2", "not x", "'-'.join(x)", "b'-'.join(x)", "''.join(map(str, x))",
    "print(x, file=out); out", "print(1, 2, sep=x, file=out); out", "lambda: x", "(lambda: (yield from x))()", "type('T', (x,), {})", "type('T', (), x)", "[1, 2].append(x)", "{}.update(x)", "[].extend(x)", "{x: 1}", "{x}", "int.from_bytes(x, 'big')", "[0] * x", "'ab' * x", "x * 2", "x + x",
    "a, b = x\n[a, b]", "a, *b = x\n[a, b]", "(a, b), c = x\n[a, b, c]", "[a] = x\na", "for a in x: out.write(a)\nout", "for a, b in x: out.write([a, b])\nout", "for a in x: break\nelse: a = 'none'\na",
    "while x: return 'true'\n'false'", "if x: return 'true'\n'false'", "assert x\n'passed'", "assert not x, x\n'passed'", "with x: out.write('in')\nout", "with x as y: out.write(y)\nout", "raise x\n0", "raise ValueError from x\n0",
    "try: raise KeyError(1)\nexcept x: return 'caught'\n0", "del x[0]\nx", "del x['a']\nx", "del x[0:1]\nx", "del x.attr\nx", "x.attr = 5\nx.attr", "x[0] = 5\nx", "x['a'] = 5\nx", "x[0:1] = [5, 6]\nx", "x[0] += 1\nx", "x.attr += 1\nx.attr",
    "class C(x): pass\nC.__name__", "class C(metaclass=x): pass\nC.__name__", "@x\ndef f(): return 1\nf", "global kept\nkept = x\nkept", "y = z = x\ny is z", "y: int = x\ny", "return x\n0",
    "match x:\n    case []: return 'empty sequence'\n    case [a]: return ['one', a]\n    case [a, *b]: return ['more', a, b]\n    case {'a': b}: return ['mapping', b]\n    case {}: return 'mapping'\n    case int() | float(): return 'number'\n    case str(a): return ['text', a]\n    case None: return 'none'\n    case _: return 'other'\n0",
    "match x:\n    case 1: return 'one'\n    case 'a': return 'a'\n    case True: return 'true'\n    case 1.5: return 'float'\n    case object(attr=a): return a\n0", "async def f(): return x\nf().close()", "nonlocal_test = [x]\ndef f():\n    nonlocal nonlocal_test\n    nonlocal_test = x\nf()\nnonlocal_test",
]

# Classes with a single special method. The text after "return" may use `self` and `other`.
ONE_METHOD = {
    "__getitem__(self, other)": ["if isinstance(other, int) and other > 2: raise IndexError\n        return other", "return {'a': 1}[other]"],
    "__setitem__(self, other, value)": ["self.last = [other, value]"], "__delitem__(self, other)": ["self.last = other"],
    "__iter__(self)": ["return iter([1, 2])", "yield 1\n        yield 2", "return 5"], "__next__(self)": ["return 1", "raise StopIteration"], "__reversed__(self)": ["return iter([2, 1])"],
    "__index__(self)": ["return 1", "return 'a'"], "__int__(self)": ["return 4", "return 1.5"], "__float__(self)": ["return 2.5", "return 2"], "__complex__(self)": ["return 1j"],
    "__len__(self)": ["return 0", "return 2", "return -1", "return 'a'"], "__length_hint__(self)": ["return 3"], "__contains__(self, other)": ["return True", "return 0", "return 'yes'"],
    "__bool__(self)": ["return False", "return True", "return 0"], "__eq__(self, other)": ["return True", "return NotImplemented", "return 'eq'"], "__ne__(self, other)": ["return 'ne'"],
    "__lt__(self, other)": ["return True", "return NotImplemented"], "__le__(self, other)": ["return 'le'"], "__gt__(self, other)": ["return True"], "__ge__(self, other)": ["return 'ge'"],
    "__hash__(self)": ["return 5", "return 'a'"], "__str__(self)": ["return 'text'", "return 5"], "__repr__(self)": ["return 'shown'", "return None"], "__format__(self, other)": ["return 'format ' + other", "return 1"],
    "__bytes__(self)": ["return b'raw'", "return 'a'"], "__fspath__(self)": ["return 'path'"], "__call__(self, *others)": ["return ['called', others]"], "__enter__(self)": ["return 'entered'"], "__exit__(self, *others)": ["return True"],
    "__getattr__(self, other)": ["return 'got ' + other", "raise AttributeError(other)"], "__getattribute__(self, other)": ["return 'always ' + other"], "__setattr__(self, other, value)": ["raise KeyError(other)"], "__delattr__(self, other)": ["raise KeyError(other)"],
    "__neg__(self)": ["return 'neg'"], "__pos__(self)": ["return 'pos'"], "__invert__(self)": ["return 'invert'"], "__abs__(self)": ["return 'abs'"], "__round__(self, *others)": ["return ['round', others]"], "__trunc__(self)": ["return 3"], "__floor__(self)": ["return 3"], "__ceil__(self)": ["return 4"],
    "__divmod__(self, other)": ["return ['divmod', other]"], "__rdivmod__(self, other)": ["return ['rdivmod', other]"], "__dir__(self)": ["return ['b', 'a']"], "__await__(self)": ["return iter([])"], "__iadd__(self, other)": ["return ['iadd', other]", "return NotImplemented"],
    "__instancecheck__(self, other)": ["return True"], "__subclasscheck__(self, other)": ["return True"], "__mro_entries__(self, other)": ["return (int,)"], "__get__(self, *others)": ["return 'get'"], "__set__(self, *others)": ["return None"], "__missing__(self, other)": ["return 'missing'"],
}
# These two mean the class as a whole, not one operator.
BOTH_CONTEXT = {"with_enter_exit": "    def __enter__(self): return 'entered'\n    def __exit__(self, *others): return {}", "iterator": "    def __iter__(self): return self\n    def __next__(self): raise StopIteration"}
# What a one-method object meets from the left and from the right.
PARTNERS = ["1", "'a'", "[1]", "(1,)", "1.5", "None", "Plain()"]

# No result can be compared, or the call would end, block or leave the program.
NEVER = {
    "breakpoint", "copyright", "credits", "exit", "help", "input", "license", "open", "quit", "id", "hash", "dir", "globals", "locals", "vars", "exec", "compile", "eval", "print", "super", "object", "aiter", "anext", "delattr", "setattr", "BaseException", "type",
}
# "usual combinations" of functions with several arguments that a table of equal axes would not reach.
CALLS = [
    "map(func, [1, 2], 'ab')", "map(func, [1, 2, 3], (4, 5), 'abc')", "map(lambda a, b: a + b, [1], [2])", "map(None, [1])", "zip()", "zip([1, 2], 'ab', (3, 4))", "zip([1, 2], [1], strict=True)", "zip([1], [1, 2], strict=True)", "zip([1], [1], strict=False)",
    "sum([[1], [2]], [])", "sum([(1,), (2,)], ())", "sum(['a'], '')", "sum([b'a'], b'')", "sum([1.5, 2])", "sum([1, 2], start=5)", "sum([1, 2], 0.5)", "sum([True, True])", "sum([1j, 2])", "sum([0.1] * 10)",
    "min(1, 2)", "min(2, 1, 3)", "min([1, 2], [0])", "min('ab', key=ord)", "min([], default=5)", "min([], default=None)", "min(1, 2, default=3)", "min([3, -4], key=abs)", "min((1, 'a'), (1, 'b'))", "max(1, 2.5)", "max('a', 'b', key=ord)", "max([], default=0)", "max([[1], [2]])", "max(1, 'a')", "max({'a': 1, 'b': 0}, key={'a': 1, 'b': 0}.get)",
    "sorted([3, 1, 2], reverse=True)", "sorted('bca', key=ord)", "sorted([2, -3, 1], key=abs, reverse=True)", "sorted([1, 'a'])", "sorted([(1, 'b'), (1, 'a')])", "sorted({'b': 1, 'a': 2})", "sorted({'b': 1, 'a': 2}.items(), key=lambda pair: pair[1])", "sorted([3, 1], key=None)", "sorted([3, 1], None)", "sorted([1, 0], reverse=2)", "sorted([None, 1])",
    "enumerate('ab', 1)", "enumerate('ab', start=5)", "enumerate(iterable='ab', start=-1)", "enumerate([], 'a')", "int('ff', 16)", "int('0b11', 0)", "int('z', 36)", "int(b'12')", "int('1_000')", "int(' 5 ')", "int('5', base=8)", "int(5, 10)", "int('')", "int('1.5')", "int('10', 1)", "int(x='1')", "int('\\u0663')", "int(-1.9)", "int(1e30)",
    "float('1e3')", "float(' nan ')", "float('1_0.5')", "float('infinity')", "float('')", "float('1,5')", "complex('1+2j')", "complex(1, 2)", "complex(real=1, imag=2)", "complex('1 + 2j')", "str(b'ab', 'utf-8')", "str(b'\\xff', 'utf-8')", "str(b'\\xff', 'utf-8', 'replace')", "str(b'ab', encoding='ascii', errors='strict')", "str(object='a')", "str('a', 'utf-8')", "str(1, 2)",
    "bytes('ab', 'utf-8')", "bytes('ab', encoding='ascii')", "bytes('ab')", "bytes(3)", "bytes([1, 2])", "bytes([256])", "bytes('\\xe9', 'ascii', 'ignore')", "bytes((1, 2))", "bytes(range(3))", "bytearray(3)", "bytearray('ab', 'utf-8')", "bytearray([1, 2])",
    "dict(a=1)", "dict([('a', 1)], b=2)", "dict({'a': 1}, a=2)", "dict([['a', 1]])", "dict(['ab'])", "dict([1])", "dict([(1, 2, 3)])", "dict(zip('ab', [1, 2]))", "dict({'a': 1}, **{'b c': 2})", "dict({1: 2}.items())", "dict({}, {})", "list('ab')", "list({'a': 1})", "list([1], [2])", "tuple('ab')", "set('aa')", "frozenset('aa')", "list(iterable=[1])",
    "range(5)[1:3]", "range(1, 10, 3)[-1]", "range(3) == range(0, 3)", "range(3, stop=5)", "range(1, 2, 0)", "3 in range(0, 9, 3)", "'a' in range(3)", "3.0 in range(5)", "len(range(-5, 5, 3))", "range(5)[::-1]", "slice(1, 2, 3).start", "slice(5).stop", "slice(1, None).indices(3)",
    "pow(2, -1)", "pow(2, 5, 7)", "pow(3, -1, 7)", "pow(2, 3, 0)", "pow(base=2, exp=3)", "pow(2, 3, mod=5)", "pow(2.0, 3, 5)", "pow(-8, 1/3)", "pow(0, -1)", "round(2.5)", "round(3.5)", "round(2.675, 2)", "round(1234, -2)", "round(2.5, None)", "round(-0.5)", "round(1.25, ndigits=1)", "round(number=1.5)", "round(float('nan'))", "divmod(-7, 2)", "divmod(7, -2.5)", "divmod(1, 0)", "abs(-0.0)", "abs(3+4j)",
    "isinstance(1, (int, str))", "isinstance(True, int)", "isinstance(1, int | str)", "isinstance([], (str, (list, tuple)))", "isinstance(1, 'int')", "isinstance(None, type(None))", "issubclass(bool, int)", "issubclass(int, (str, object))", "issubclass(1, int)", "callable(Plain)", "getattr(Plain(), 'attr')", "getattr(Plain(), 'nope')", "getattr(Plain(), 'nope', None)", "getattr('a', 'upper')()", "getattr(1, 2)", "hasattr([], 'append')", "hasattr(1, 1)",
    "next(iter([]), 'end')", "next(iter([]))", "next([])", "iter(func, 1)", "iter([1, 2, 3].pop, 1)", "iter(5)", "iter([1], 1)", "reversed({'a': 1, 'b': 2})", "reversed('ab')", "reversed({1})", "reversed(range(3))", "reversed((1, 2))", "filter(lambda v: v > 1, [1, 2, 3])", "filter(None, 'a')", "filter(str.isdigit, 'a1')", "any([])", "all([])", "any(v > 1 for v in [1, 2])",
    "chr(97)", "chr(1114112)", "chr(-1)", "ord('ab')", "ord('')", "ord(b'a')", "bin(-5)", "oct(8)", "hex(255)", "hex(-255)", "bin(True)", "hex(1.5)", "ascii('\\xe9\\u20ac')", "repr('a\\'b')", "repr('\\n\\t\\x00\\x7f')", "repr(\"a'b\\\"c\")", "format(1234567.891, ',.2f')", "format(5, '03d')", "format(5, '+')", "format(5, '#x')", "format('a', '^5')", "format('abc', '.2')", "format(True, 'd')", "format(1.0, 'g')", "format(0.5, '%')", "format(5, 's')", "format([1], '>5')", "format(255, '_b')", "format(1e100, '')",
    "eval('1 + 2')", "eval('x', {'x': 5})", "eval('x', {}, {'x': 6})", "eval('1 +')", "eval('nope')", "type(1)", "type('T', (), {'a': 1}).a", "type('T', (Plain,), {})().attr", "type(1, 2)", "type(None)()", "type([])([1])", "object() == object()", "object().attr", "hash(1) == hash(1.0) == hash(True)", "hash((1, 2)) == hash((1, 2))", "hash([])", "hash('a') == hash('a')", "hash(-1)", "hash(2**40)",
    "print(1, 'a', None, file=out); out", "print(1, 2, sep='-', end='!', file=out); out", "print(file=out); out", "print(1, sep=None, end=None, file=out); out", "print(1, sep=1, file=out); out", "print(1, flush=True, file=out); out", "print(*[1, 2], sep='', file=out); out", "print('a', nope=1)",
    "setattr(Plain(), 'b', 1)", "setattr(1, 'b', 1)", "delattr(Plain(), 'nope')", "vars(Plain())['attr']", "sorted(vars(Plain()))", "vars(1)", "memoryview(b'abc')[1]", "memoryview(b'abc')[1:].tobytes()", "memoryview('a')", "property(len).fget", "staticmethod(len)([1])", "classmethod(len)", "super(Plain)", "dir(Plain())[-2:]", "'attr' in dir(Plain())", "callable(None)", "bool()", "int()", "str()", "float()", "complex()", "bytes()", "list()", "dict()", "set()", "tuple()", "frozenset()", "object", "bytearray()",
    # These were the examples of causes that are fixed.
    "class A:\n    @property\n    def x(self): return 1\n    @x.deleter\n    def x(self): pass\nA().x",
    "def f(x: None | int): return x\nf(1)",
    "isinstance('a', int | str)",
    "str(b'a', encoding='utf-8')",
    "keys = {'a': 1}.keys()\n[list(keys), list(keys)]",
    "(1.5).as_integer_ratio()",
    "error = ValueError('x')\nerror.add_note('more')\nstr(error)",
    "bin(True)",
    "int | 5",
]

# The example of each cause in STATUS.md. Both engines run it, so the page shows real results. The last line is the value.
# Errors that an ordinary mistake raises. STATUS.md shows the first one whose text differs.
TEXT_EXAMPLES = {
    ("old = x; x += y; [x, old]", ("1", "'a'")): "x = 1; x += 'a'", ("x + y", ("1", "'a'")): "1 + 'a'", ("len(x)", ("1",)): "len(1)", ("x[0]", ("None",)): "None[0]", ("x()", ("1",)): "1()",
    ("int(x)", ("[]",)): "int([])", ("x < y", ("1", "'a'")): "1 < 'a'", ("next(x)", ("[]",)): "next([])",
}
EXAMPLES = {
    "big-int": "2 ** 64",
    "subclass-of-built-in": "class Stack(list): pass\nlen(Stack([1, 2]))",
    "async": "async def main(): return 1\nmain().close()",
    "several-bases": "class A: pass\nclass B: pass\nclass C(A, B): pass\nC.__name__",
    "method-as-key": "len({'a'.upper})",
    "late-error": "enumerate(5)",
    "iter-with-stop": "list(iter([1, 2, 0].pop, 1))",
    "object-repr": "repr(Plain())",
    "except-star": "try: raise KeyError(1)\nexcept* KeyError: pass\n'caught'",
    "metaclass": "class Meta(type): pass\nclass C(metaclass=Meta): pass\nC.__name__",
    "exception-context": "try:\n    try: 1 / 0\n    except ZeroDivisionError: raise KeyError('a')\nexcept KeyError as error:\n    before = error.__context__\ntype(before).__name__",
    "type-three-arguments": "type('T', (), {'a': 1}).a",
    "format-of-objects": "f'{None:>8}'",
    "attribute-hooks": "class A:\n    def __setattr__(self, name, value): raise KeyError(name)\na = A()\na.x = 1\na.x",
    "root-of-negative": "(-8) ** 0.5",
    "reflected-with-bytes": "class A:\n    def __radd__(self, other): return 'asked'\nb'' + A()",
    "memoryview": "memoryview(b'ab')[0]",
    "type-parameters": "def f[T](x: T): return x\nlen(f.__type_params__)",
    "accepts-wrong-syntax": "{w := 1: 2}",
    "named-subject": "match x := 5:\n    case 5: pass\nx",
    "slice-indices": "slice(1, 9, 2).indices(5)",
    "slice-as-key": "{slice(1): 2}[slice(1)]",
    "enumerate-start": "list(enumerate('a', 1.5))",
    "iterator-types": "type(zip()).__name__",
    "function-repr": "repr(len)",
    "ellipsis-repr": "repr(...)",
    "classmethod-object": "callable(classmethod(len))",
    "type-of-argument": "'a'.encode(None)",
    "empty-codec": "b''.decode('nope')",
    "attribute-error-type": "setattr(5, 'x', 1)",
    "class-subscript": "int[0]",
    "memory-error": "'a' * 2 ** 62",
    "complex-arithmetic": "1 / (1+2j)",
    "slice-order": "slice(1) < slice(2)",
    "index-times-sequence": "class A:\n    def __index__(self): return 2\nn = A()\nn *= 'a'\nn",
    "bytes-of-sequence": "class A:\n    def __getitem__(self, index): return [1, 2][index]\nbytes(A())",
    "trunc": "class A:\n    def __trunc__(self): return 3\nint(A())",
    "instance-check": "class A:\n    def __instancecheck__(self, value): return True\nisinstance(1, A())",
    "empty-issubclass": "issubclass(5, ())",
    "format-index-error": "'{0[0]}'.format(5)",
    "missing-item-method": "class A:\n    def __setitem__(self, key, value): pass\na = A()\ndel a[0]\na",
    "bytearray-step": "data = bytearray(b'abc')\ndata[::0] = 7\ndata",
}
