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

# The forms of the built-in names that the generated calls leave out: NEVER, more than three arguments, and keywords of any name.
# forms.gaps() compares this with CPython, so a form without a call stops the status.
FORMS = [
    # They look at their caller. The first ones run in a function, the ones with exec at the top of a module.
    "dir()", "a = 1\nb = 2\ndir()", "def f(p, *q, r=1):\n    s = 2\n    return dir()\nf(1)", "def f():\n    a = 1\n    def g():\n        b = a\n        return dir()\n    return g()\nf()", "a = 1\n[dir() for b in [1]]",
    "class A:\n    a = 1\n    names = dir()\n[name for name in A.names if name[0] != '_']", "space = {}\nexec('b = 1\\na = dir()', space)\n[name for name in space['a'] if name[0] != '_']",
    "a = 1\ndel a\ndir()", "dir(Plain()) == sorted(dir(Plain()))", "'upper' in dir('a')", "'attr' in dir(Plain)", "class A:\n    def __dir__(self): return ['b', 'a']\ndir(A())",
    "vars()", "a = 1\nb = 2\nvars()", "class A:\n    a = 1\n    names = vars()\n[name for name in A.names if name[0] != '_' and name != 'names']", "space = {}\nexec('b = 1\\na = vars()', space)\nspace['a'] is space", "class A:\n    a = 1\nvars(A)['a']",
    "locals()", "a = 1\nlocals()", "def f(p, *q, r=1):\n    s = 2\n    return locals()\nf(1)", "space = {}\nexec('a = locals()', space)\nspace['a'] is space", "def f():\n    a = 1\n    locals()['a'] = 2\n    return a\nf()",
    "type(globals())", "'func' in globals()", "globals()['func'](1)", "space = {}\nexec('a = globals()', space)\nspace['a'] is space",
    "class A(Plain):\n    def method(self): return ['A', super().method()]\nA().method()", "class A(Plain):\n    def method(self): return ['A', super(A, self).method()]\nA().method()", "class A(Plain): pass\nsuper(A, A()).method()", "class A(Plain): pass\nsuper(A, A).method(A())", "type(super(Plain)).__name__",
    "class A:\n    @classmethod\n    def make(cls): return cls.__name__\nclass B(A):\n    @classmethod\n    def make(cls): return ['B', super().make()]\nB.make()", "super()",
    # Code
    "exec('a = 1')", "space = {}\nexec('a = 1', space)\nspace['a']", "all_of, own = {}, {}\nexec('a = 1', all_of, own)\n['a' in all_of, own]", "exec('a = b', {'b': 1}, None)", "def f():\n    a = []\n    def g(): a.append(1)\n    return a, g\na, g = f()\nexec(g.__code__, {}, closure=g.__closure__)\na",
    "eval('[x, y]', {'x': 5}, {'y': 6})", "eval('x', None, {'x': 6})", "x = 3\neval('x')", "eval(' 1 + 2 ')", "eval('dir()', {'__builtins__': {'dir': dir}, 'a': 1})",
    "eval(compile('1 + 2', 'name', 'eval'))", "space = {}\nexec(compile('a = 1', 'name', 'exec'), space)\nspace['a']", "exec(compile('a = 1', 'name', 'single'), {})", "compile('1', 'name', 'other')", "eval(compile('1', 'name', 'eval', 0))", "eval(compile('1', 'name', 'eval', 0, True))", "eval(compile('1', 'name', 'eval', 0, True, 1))",
    "eval(compile(source='1', filename='name', mode='eval'))", "eval(compile('1', 'name', 'eval', flags=0, dont_inherit=True, optimize=0))", "eval(compile('1', 'name', 'eval', _feature_version=12))", "eval(compile('1', filename='name', mode='eval'))", "eval(compile('1', 'name', mode='eval'))", "compile('1', 'name', 'eval').co_filename",
    # Objects
    "type('T', (), {})()", "type('T', (), {}).__name__", "class A:\n    def __init_subclass__(cls, **named): cls.named = named\ntype('T', (A,), {}, a=1).named", "type()", "type('T', ())", "type(object())", "object()", "object(1)", "[type(id(1)), id(func) == id(func)]", "hash(func) == hash(func)",
    "it = Plain()\nsetattr(it, 'attr', 5)\nit.attr", "it = Plain()\ndelattr(it, 'attr')\nhasattr(it, 'attr')", "setattr(Plain(), 'b')", "p = property(func, func, func, 'text')\n[p.fget is func, p.fset is func, p.fdel is func, p.__doc__]", "p = property(fget=func, fset=None, fdel=None, doc='text')\n[p.fget is func, p.fset, p.fdel, p.__doc__]", "[property().fget, property(func).fset, property(func, len).fset is len, property(func, len, None).fdel]",
    "p = property(func)\n[p.getter(len).fget is len, p.setter(len).fset is len, p.deleter(len).fdel is len, p.fset]",
    # Iterators
    "async def count():\n    yield 1\nstep = anext(aiter(count()))\ntry: step.send(None)\nexcept StopIteration as error: result = error.value\nresult", "async def count():\n    if False: yield 1\nstep = anext(aiter(count()), 'end')\ntry: step.__await__().send(None)\nexcept StopIteration as error: result = error.value\nresult", "aiter([1])", "anext([1])",
    # Text that goes to the output or a file. The result is None, and a case compares what arrives.
    "print()", "print(1)", "print(1, 'a')", "print(1, 'a', None)", "print(1, sep='-', end='.', flush=False, file=out); out",
    "f = open('/dev/null')\nseen = [f.name, f.mode, f.read(), f.closed]\nf.close()\n[seen, f.closed]", "f = open('/dev/null', 'rb')\nseen = [f.mode, f.read()]\nf.close()\nseen", "f = open('/dev/null', 'rb', 0)\nseen = f.read()\nf.close()\nseen", "f = open('/dev/null', 'w', -1, 'utf-8')\nseen = [f.encoding, f.write('ab')]\nf.close()\nseen",
    "f = open('/dev/null', 'w', -1, 'ascii', 'replace')\nseen = [f.errors, f.write('\\xe9')]\nf.close()\nseen", "f = open('/dev/null', 'r', -1, 'utf-8', 'strict', '')\nseen = f.read()\nf.close()\nseen", "f = open('/dev/null', 'r', -1, 'utf-8', 'strict', None, True)\nseen = f.read()\nf.close()\nseen", "f = open('/dev/null', 'r', -1, 'utf-8', 'strict', None, True, None)\nseen = f.read()\nf.close()\nseen",
    "f = open(file='/dev/null', mode='w', buffering=-1, encoding='utf-8', errors='strict', newline='\\n', closefd=True, opener=None)\nseen = [f.mode, f.encoding, f.errors]\nf.close()\nseen", "import os\nf = open('/dev/null', opener=lambda path, flags: os.open(path, flags))\nseen = f.read()\nf.close()\nseen", "open('/dev/null', 'q')", "open('/dev/null', 'rb', encoding='utf-8')", "open('/nowhere/at/all')",
    # Keywords of any name, and forms with more arguments
    "dict(a=1, b=2)", "d = {'a': 1}\nd.update(b=2)\nd", "d = {}\nd.update([('a', 1)], b=2)\nd", "'{a} {b}'.format(a=1, b=2)", "'{} {a}'.format(1, a=2)",
    "import sys\nold = sys.breakpointhook\nsys.breakpointhook = func\ntry: result = [breakpoint(), breakpoint(1), breakpoint(1, 2), breakpoint(a=1)]\nfinally: sys.breakpointhook = old\nresult",
    "memoryview(object=b'ab').tolist()", "memoryview(b'abcd').cast('B', [2, 2]).tolist()", "memoryview(b'abcd').cast('H').itemsize", "memoryview(b'abcd').cast(format='B', shape=[2, 2]).shape", "memoryview(b'ab').hex()", "memoryview(b'ab').hex(':')", "memoryview(b'abcd').hex(':', 2)", "memoryview(b'abcd').hex(sep=':', bytes_per_sep=2)",
    # Exceptions with a constructor or a method of their own
    "e = UnicodeDecodeError('utf-8', b'\\xff', 0, 1, 'why')\n[e.args, str(e), e.encoding, e.object, e.start, e.end, e.reason]", "e = UnicodeEncodeError('ascii', '\\xe9', 0, 1, 'why')\n[e.args, str(e), e.encoding, e.object, e.start, e.end, e.reason]", "e = UnicodeTranslateError('\\xe9', 0, 1, 'why')\n[e.args, str(e), e.object, e.start, e.end, e.reason]",
    "e = ImportError('m', name='n', path='p')\n[e.args, str(e), e.msg, e.name, e.path]", "e = ModuleNotFoundError('m', name='n', path='p')\n[e.args, e.name, e.path]", "e = NameError('m', name='n')\n[e.args, e.name]", "e = UnboundLocalError('m', name='n')\n[e.args, e.name]", "e = AttributeError('m', name='n', obj=5)\n[e.args, e.name, e.obj]",
    "e = OSError(2, 'm', 'file')\n[type(e), e.args, str(e), e.errno, e.strerror, e.filename]", "e = OSError(2, 'm', 'one', None, 'two')\n[type(e), str(e), e.filename, e.filename2]", "e = OSError(13, 'm')\n[type(e), str(e), e.filename]", "e = StopIteration(5)\n[e.value, e.args]", "e = StopIteration()\ne.value", "[SystemExit().code, SystemExit(3).code, SystemExit(1, 2).code]", "e = KeyError('a')\n[str(e), repr(e)]",
    "e = SyntaxError('m', ('file', 1, 2, 'text'))\n[str(e), e.msg, e.filename, e.lineno, e.offset, e.text]", "ValueError(a=1)",
    "e = ExceptionGroup('m', [ValueError(1), KeyError(2)])\n[str(e), e.message, e.exceptions]", "e = BaseExceptionGroup('m', [ValueError(1)])\n[type(e), e.exceptions]", "e = BaseExceptionGroup('m', [KeyboardInterrupt(1)])\n[type(e), e.exceptions]", "ExceptionGroup('m', [])", "ExceptionGroup('m', [KeyboardInterrupt()])", "ExceptionGroup('m')",
    "g = ExceptionGroup('m', [ValueError(1), KeyError(2)])\n[g.split(KeyError)[0].exceptions, g.split(KeyError)[1].exceptions, g.subgroup(KeyError).exceptions, g.subgroup(TypeError), g.derive([ValueError(3)]).exceptions]", "ExceptionGroup('m', [ValueError(1)]).split(ValueError)[1]", "ExceptionGroup('m', [ValueError(1)]).subgroup(ValueError).exceptions", "ExceptionGroup('m', [ValueError(1)]).derive([KeyError(2)]).exceptions",
    "BaseExceptionGroup('m', [ValueError(1)]).split(ValueError)[1]", "BaseExceptionGroup('m', [ValueError(1)]).subgroup(ValueError).exceptions", "BaseExceptionGroup('m', [ValueError(1)]).derive([KeyError(2)]).exceptions",
    "e = IndentationError('m', ('file', 1, 2, 'text'))\n[str(e), e.msg, e.lineno]", "e = TabError('m', ('file', 1, 2, 'text'))\n[str(e), e.msg, e.lineno]",
    # Methods whose arguments have to fit together
    "'a\\xe9'.encode('utf-8')", "'a\\xe9'.encode('ascii', 'replace')", "'a\\xe9'.encode(encoding='utf-8')", "'a\\xe9'.encode('ascii', errors='ignore')", "'a\\xe9'.encode(encoding='ascii', errors='xmlcharrefreplace')", "b'a\\xc3\\xa9'.decode(encoding='utf-8')", "b'a\\xe9'.decode('utf-8', errors='replace')",
    "bytes('a\\xe9', 'ascii', errors='ignore')", "bytes(source='a', encoding='utf-8', errors='strict')", "bytes(source=[1])", "bytearray('a\\xe9', 'ascii', 'ignore')", "bytearray('a', encoding='utf-8', errors='strict')", "bytearray(source=[1])",
    *(f"{value}.{call}" for value in ("b'a'", "bytearray(b'a')") for call in ("center(4, b'-')", "ljust(4, b'-')", "rjust(4, b'-')", "index(b'a', 0)", "rindex(b'a', 0)")), "b = bytearray(b'aba')\nb.remove(97)\nb", "bytearray(b'a').remove(97)",
    "(258).to_bytes(4, 'little')", "(258).to_bytes(4, byteorder='little')", "(258).to_bytes(length=4, byteorder='big', signed=True)", "(-2).to_bytes(2, 'big', signed=True)", "int.from_bytes(b'\\x01\\x02', byteorder='little')", "int.from_bytes(bytes=b'\\xff', byteorder='big', signed=True)", "True.to_bytes(2, 'little')", "True.to_bytes(2, byteorder='little')", "bool.from_bytes(b'\\x01', byteorder='little')",
    "view = memoryview(b'ab')\nview.release()\nview.tolist()", "memoryview(b'ab').release()", "[item.__name__ for item in bool.mro()]", "type.mro(int)",
    "def f():\n    try: yield 1\n    except KeyError as e: yield ['caught', e.args]\ng = f()\nnext(g)\ng.throw(KeyError('a'))", "def f():\n    try: yield 1\n    except KeyError as e: yield ['caught', e.args]\ng = f()\nnext(g)\ng.throw(KeyError)", "gen(1).throw(KeyError('a'))", "def f():\n    try: yield 1\n    except KeyError as e: yield ['caught', e.args]\ng = f()\nnext(g)\ng.throw(KeyError, 'a')", "def f():\n    try: yield 1\n    except KeyError as e: yield ['caught', e.args]\ng = f()\nnext(g)\ng.throw(KeyError, KeyError('a'), None)",
    # Keywords whose value has to show
    "'a\\tb'.expandtabs(tabsize=3)", "b'a\\tb'.expandtabs(tabsize=3)", "bytearray(b'a\\tb').expandtabs(tabsize=3)", "'a\\nb'.splitlines(keepends=True)", "b'a\\nb'.splitlines(keepends=True)", "bytearray(b'a\\nb').splitlines(keepends=True)",
    "bytearray('a\\xe9', 'ascii', errors='ignore')", "bytearray(b'a\\xe9').decode('ascii', errors='ignore')", "(255).to_bytes(1, 'big', signed=True)", "a = [-3, 1, 2]\na.sort(key=abs)\na",
    "p = property(func, fset=len, fdel=len)\n[p.fset is len, p.fdel is len]", "eval(compile('__debug__', 'name', 'eval', optimize=1))", "type(compile('1', 'name', 'eval', flags=1024)).__name__", "compile('(x := 1)', 'name', 'eval', flags=1024, _feature_version=7)",
    "open('/dev/null', buffering=0)", "open('/dev/null', closefd=False)", "open('/dev/null', newline='x')", "f = open('/dev/null', errors='ignore')\nseen = f.errors\nf.close()\nseen", "import os\nf = open('/nowhere/at/all', opener=lambda path, flags: os.open('/dev/null', flags))\nseen = f.read()\nf.close()\nseen",
    # The input is empty. exit() closes it, so these come last.
    "input()", "input('text')", "exit()", "exit(3)", "exit(code=3)", "quit()", "quit(3)", "quit(code=3)", "try: exit(code=3)\nexcept SystemExit as error: result = error.code\nresult", "try: quit(code=3)\nexcept SystemExit as error: result = error.code\nresult",
]
# These cannot give a result, but they have to end like this.
ENDS_WITH = {"input": "EEOFError", "exit": "ESystemExit", "quit": "ESystemExit"}
# Keywords that change no answer, whatever their value.
NO_EFFECT = {
    "bool.from_bytes": "signed=",  # every number but 0 is True, with a sign or without
    "bool.to_bytes": "signed=",  # True and False fit into every size
    "compile": "dont_inherit=",  # it is about the __future__ imports of the caller, and the matrix has none
}
# There is nothing to compare.
NOT_CALLED = {
    "help": "it prints the documentation of CPython itself",
    "copyright": "it prints a text about CPython",
    "credits": "it prints a text about CPython",
    "license": "it prints a text about CPython and waits for a key",
}

# The example of each cause in STATUS.md. Both engines run it, so the page shows real results. The last line is the value.
# Errors that an ordinary mistake raises. STATUS.md shows the first one whose text differs.
TEXT_EXAMPLES = {
    ("old = x; x += y; [x, old]", ("1", "'a'")): "x = 1; x += 'a'", ("x + y", ("1", "'a'")): "1 + 'a'", ("len(x)", ("1",)): "len(1)", ("x[0]", ("None",)): "None[0]", ("x()", ("1",)): "1()",
    ("int(x)", ("[]",)): "int([])", ("x < y", ("1", "'a'")): "1 < 'a'", ("next(x)", ("[]",)): "next([])",
}

# Every example of a cause that is gone. It must not come back.
FIXED = [
    "e = SyntaxError('text', ('file', 1, 2, 'code'))\n[e.msg, e.lineno]",
    "e = UnicodeDecodeError('utf-8', b'a', 0, 1, 'why')\n[e.start, e.reason]",
    "OSError(2, 'text', None).args",
    "type(id(1))",
    "def f(p, *q, r=1): return list(locals())\nf(1)",
    "exit(code=3)",
    "__debug__",
    "len({'a'.upper})",
    "enumerate(5)",
    "list(iter([1, 2, 0].pop, 1))",
    "repr(Plain())",
    "try:\n    try: 1 / 0\n    except ZeroDivisionError: raise KeyError('a')\nexcept KeyError as error:\n    before = error.__context__\ntype(before).__name__",
    "type('T', (), {'a': 1}).a",
    "f'{None:>8}'",
    "class A:\n    def __setattr__(self, name, value): raise KeyError(name)\na = A()\na.x = 1\na.x",
    "(-8) ** 0.5",
    "class A:\n    def __radd__(self, other): return 'asked'\nb'' + A()",
    "{w := 1: 2}",
    "match x := 5:\n    case 5: pass\nx",
    "list(enumerate('a', 1.5))",
    "repr(len)",
    "repr(...)",
    "callable(classmethod(len))",
    "'a'.encode(None)",
    "setattr(5, 'x', 1)",
    "1 / (1+2j)",
]

EXAMPLES = {
    "format-index-error": ("'{0[0]}'.format(5)",),
    "big-int": ("2 ** 64",),
    "subclass-of-built-in": (
        "class Stack(list): pass\nlen(Stack([1, 2]))",
        "class A(int): pass\nA.__name__",
        "class A(float): pass\nA.__name__",
        "class A(complex): pass\nA.__name__",
        "class A(str): pass\nA.__name__",
        "class A(bytes): pass\nA.__name__",
        "class A(tuple): pass\nA.__name__",
        "class A(type): pass\nA.__name__",
    ),
    "async": ("async def main(): return 1\nmain().close()",),
    "except-star": (
        "try: raise KeyError(1)\nexcept* KeyError: pass\n'caught'",
        "ExceptionGroup('a', [ValueError(1)]).message",
    ),
    "several-bases": ("class A: pass\nclass B: pass\nclass C(A, B): pass\nC.__name__",),
    "memoryview": ("memoryview(b'ab')[0]",),
    "metaclass": ("class Meta(type): pass\nclass C(metaclass=Meta): pass\nC.__name__",),
    "type-parameters": (
        "def f[T](x: T): return x\nlen(f.__type_params__)",
        "class A[T]: pass\nlen(A.__type_params__)",
    ),
    "empty-annotations": ("class A: pass\nA.x: int = 1\n__annotations__",),
    "accepts-wrong-syntax": ("[5, 6, 7][w := 1:]",),
    "yield-in-annotation": ("def f():\n    x: (yield) = 1\n    return x\ntype(f()).__name__",),
    "slice-indices": ("slice(1, 9, 2).indices(5)",),
    "none-type-call": ("type(None)()",),
    "slice-as-key": ("{slice(1): 2}[slice(1)]",),
    "empty-pop": ("{}.pop([], None)",),
    "view-mapping": (
        "len({'a': 1}.keys().mapping)",
        "len({'a': 1}.values().mapping)",
        "len({'a': 1}.items().mapping)",
    ),
    "iterator-types": (
        "type(zip()).__name__",
        "type(map(len, [])).__name__",
        "type(filter(None, [])).__name__",
        "type(enumerate([])).__name__",
        "type(reversed('ab')).__name__",
        "type(iter({})).__name__",
    ),
    "classmethod-object": (
        "hasattr(classmethod('a'), 'upper')",
        "hasattr(staticmethod('a'), 'upper')",
    ),
    "bytes-of-sequence": (
        "class A:\n    def __getitem__(self, index): return [1, 2][index]\nbytes(A())",
        "class A:\n    def __getitem__(self, index): return [1, 2][index]\nbytearray(A())",
        "class A:\n    def __getitem__(self, index): return [b'a', b'b'][index]\nb''.join(A())",
        "class A:\n    def __getitem__(self, index): return [1, 2][index]\nint.from_bytes(A(), 'big')",
    ),
    "type-of-argument": (
        "bytes(1, None)",
        "b'ab'.hex(None)",
        "bytes('a', 'nope', None)",
    ),
    "empty-codec": (
        "b''.decode('nope')",
        "'a'.encode('ascii', 'nope')",
        "b'a'.decode('ascii', 'nope')",
    ),
    "attribute-of-bytearray": (
        "data = bytearray(b'a')\ndata.x = 1\ndata.x",
        "del int.x\nint",
    ),
    "class-subscript": ("int[0]",),
    "dir-in-comprehension": ("[dir() for b in [1]]",),
    "compile-flags": (
        "type(compile('1', 'name', 'eval', flags=1024)).__name__",
        "eval(compile('1', 'name', 'eval', _feature_version=12))",
    ),
    "code-fields": (
        "(lambda: 1).__code__.co_name",
        "compile('1', 'name', 'eval').co_filename",
    ),
    "breakpoint-hook": ("import sys\ncallable(sys.breakpointhook)",),
    "globals-type": ("type(globals())",),
    "positional-sort-key": (
        "sorted([3, 1], None)",
        "[3, 1].sort(None)",
    ),
    "memory-error": ("'a' * 2 ** 62",),
    "base-that-is-no-class": ("class A:\n    def __mro_entries__(self, bases): return ()\nclass C(A()): pass\nC.__name__",),
    "slice-order": ("slice(1) < slice(2)",),
    "index-times-sequence": ("class A:\n    def __index__(self): return 2\nn = A()\nn *= 'a'\nn",),
    "hash-of-minus-one": ("hash(-1)",),
    "trunc": ("class A:\n    def __trunc__(self): return 3\nint(A())",),
    "instance-check": (
        "class A:\n    def __instancecheck__(self, value): return True\nisinstance(1, A())",
        "class A:\n    def __subclasscheck__(self, value): return True\nissubclass(int, A())",
    ),
    "empty-issubclass": ("issubclass(5, ())",),
    "missing-item-method": (
        "class A:\n    def __setitem__(self, key, value): pass\na = A()\ndel a[0]\na",
        "class A:\n    def __delitem__(self, key): pass\na = A()\na[0] = 1\na",
    ),
    "bytearray-step": ("data = bytearray(b'abc')\ndata[::0] = 7\ndata",),
}
