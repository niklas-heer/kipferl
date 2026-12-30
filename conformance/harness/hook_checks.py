"""Programs that define a special method on a class of their own and do what should call it. See hooks.py.

A line of SIMPLE is: hook, the value it returns, and expressions in which `o` is an object of a class with this hook, separated by `;;`.
A program of PROGRAMS sets `result`, and calls `hit(text)` where a hook runs. Its key is the hook and what happens.
"""

# What a class can define, taken from the library documentation of 3.12. The data model is in CPython itself, see hooks.documented().
LIBRARY = {
    "__copy__": "copy", "__deepcopy__": "copy", "__reduce__": "pickle", "__reduce_ex__": "pickle", "__getstate__": "pickle", "__setstate__": "pickle",
    "__getnewargs__": "pickle", "__getnewargs_ex__": "pickle", "__post_init__": "dataclasses", "__fspath__": "os", "__sizeof__": "sys",
    "__subclasshook__": "abc", "__isabstractmethod__": "abc", "__next__": "stdtypes", "__conform__": "sqlite3", "__wrapped__": "inspect",
    "__signature__": "inspect", "__await__": "the data model, in a part that CPython leaves out", "_missing_": "enum", "_generate_next_value_": "enum", "_ignore_": "enum", "_order_": "enum",
}

# Names of the data model that a class does not define to be called. They are attributes that the interpreter fills, or parts of a module.
NO_HOOKS = set("""
__all__ __annotations__ __bases__ __bound__ __builtins__ __cached__ __cause__ __class__ __classcell__ __closure__ __code__ __constraints__ __context__
__debug__ __defaults__ __dict__ __doc__ __file__ __func__ __future__ __globals__ __import__ __kwdefaults__ __loader__ __main__ __module__ __mro__
__name__ __objclass__ __package__ __path__ __qualname__ __self__ __spec__ __subclasses__ __suppress_context__ __traceback__ __type_params__ __value__
__weakref__
""".split())

SIMPLE = """
__bytes__ b'q' bytes(o)
__format__ 'fmt' format(o, 'x') ;; f'{o:>3}' ;; '{:a}'.format(o)
__str__ 's' str(o) ;; f'{o}' ;; '%s' % o ;; '{}'.format(o) ;; print(o)
__repr__ 'r' repr(o) ;; f'{o!r}' ;; '%r' % o ;; repr([o]) ;; repr({1: o}) ;; str(o) ;; ascii(o)
__bool__ False bool(o) ;; not o ;; 1 if o else 2 ;; any([o]) ;; list(filter(None, [o])) == [] ;; (o and 1) is o
__bool__ 2 bool(o)
__len__ 0 len(o) ;; bool(o) ;; 1 if o else 2
__len__ -1 len(o)
__length_hint__ 3 operator.length_hint(o)
__hash__ 7 hash(o) ;; len({o}) ;; {o: 1}[o]
__hash__ -1 hash(o)
__index__ 2 [1, 2, 3][o] ;; [1, 2, 3, 4][o:] ;; 'ab' * o ;; hex(o) ;; range(o) ;; int(o) ;; float(o) ;; '%d' % o ;; chr(o) ;; round(1.234, o) ;; bytes([o]) ;; math.factorial(o) ;; operator.index(o)
__int__ 2 int(o)
__float__ 2.5 float(o) ;; math.sqrt(o) ;; '%.1f' % o
__complex__ 1j complex(o)
__trunc__ 4 math.trunc(o) ;; int(o)
__floor__ 4 math.floor(o)
__ceil__ 4 math.ceil(o)
__round__ 4 round(o) ;; round(o, 1)
__abs__ 1 abs(o)
__neg__ 1 -o
__pos__ 1 +o
__invert__ 1 ~o
__add__ 9 o + 1
__sub__ 9 o - 1
__mul__ 9 o * 1
__matmul__ 9 o @ 1
__truediv__ 9 o / 1
__floordiv__ 9 o // 1
__mod__ 9 o % 1
__divmod__ 9 divmod(o, 1)
__pow__ 9 o ** 2 ;; pow(o, 2) ;; pow(o, 2, 3)
__lshift__ 9 o << 1
__rshift__ 9 o >> 1
__and__ 9 o & 1
__xor__ 9 o ^ 1
__or__ 9 o | 1
__radd__ 9 1 + o ;; sum([o]) ;; 'a' + o ;; [1] + o ;; (1,) + o
__rsub__ 9 1 - o ;; {1} - o
__rmul__ 9 1 * o ;; 'a' * o ;; [1] * o
__rmatmul__ 9 1 @ o
__rtruediv__ 9 1 / o
__rfloordiv__ 9 1 // o
__rmod__ 9 1 % o ;; 'a' % o
__rdivmod__ 9 divmod(1, o)
__rpow__ 9 2 ** o ;; pow(2, o)
__rlshift__ 9 1 << o
__rrshift__ 9 1 >> o
__rand__ 9 1 & o ;; {1} & o
__rxor__ 9 1 ^ o ;; {1} ^ o
__ror__ 9 1 | o ;; {1: 2} | o ;; {1} | o
__contains__ 1 1 in o ;; 1 not in o
__contains__ [] 1 in o
__iter__ iter([1,2]) list(o) ;; [*o] ;; 1 in o ;; dict.fromkeys(o) ;; sum(o) ;; sorted(o) ;; print(*o) ;; list(zip(o, 'ab')) ;; ''.join(map(str, o)) ;; max(o) ;; set(o) == {1, 2}
__iter__ 5 list(o)
__reversed__ iter([3]) list(reversed(o))
__call__ 5 o(1) ;; list(map(o, [1, 2])) ;; sorted([2, 1], key=o) ;; callable(o) ;; functools.partial(o, 1)()
__dir__ ['b','a'] dir(o)
__sizeof__ 1000 sys.getsizeof(o) >= 1000
__copy__ 5 copy.copy(o)
__deepcopy__ 5 copy.deepcopy(o) ;; copy.deepcopy([o])
__fspath__ '/x' os.fspath(o) ;; os.path.join(o, 'b') ;; os.path.exists(o) ;; str(pathlib.Path(o)) ;; open(o)
__getattr__ 5 o.zz ;; getattr(o, 'zz', 1) ;; hasattr(o, 'zz')
__getattribute__ 5 o.zz ;; getattr(o, 'zz', 1) ;; hasattr(o, 'zz')
__setattr__ None setattr(o, 'a', 1) ;; hasattr(o, 'a')
__delattr__ None delattr(o, 'a')
__getitem__ 5 o[1] ;; o[1:2] ;; o[1, 2] ;; o[...]
__setitem__ None operator.setitem(o, 1, 2)
__delitem__ None operator.delitem(o, 1)
__eq__ True o == 1 ;; 1 == o ;; o != 1 ;; o in [1] ;; [1].index(o) ;; [1].count(o) ;; [o] == [1] ;; {'a': o} == {'a': 1} ;; hash(o)
__eq__ 5 o == 1
__ne__ 5 o != 1 ;; 1 != o
__lt__ True o < 1 ;; 1 > o ;; len(sorted([o, o])) ;; min(1, o) is o ;; (o,) < (1,)
__gt__ True o > 1 ;; 1 < o ;; max(1, o) is o
__le__ True o <= 1 ;; 1 >= o
__ge__ True o >= 1 ;; 1 <= o
__instancecheck__ True isinstance(1, o)
__subclasscheck__ True issubclass(int, o)
__buffer__ memoryview(b'ab') bytes(memoryview(o))
"""
FILES = {"hooked.py": b"def __getattr__(name):\n    if name[0] == '_':\n        raise AttributeError(name)\n    return name * 2\ndef __dir__():\n    return ['b', 'a']\n"}
_IN_PLACE = {"iadd": "+=", "isub": "-=", "imul": "*=", "imatmul": "@=", "itruediv": "/=", "ifloordiv": "//=", "imod": "%=", "ipow": "**=", "ilshift": "<<=", "irshift": ">>=", "iand": "&=", "ixor": "^=", "ior": "|="}

PROGRAMS = {
    **{(f"__{name}__", f"o {sign} 1"): f"o = made('__{name}__', 9)()\no {sign} 1\nresult = o" for name, sign in _IN_PLACE.items()},
    ("__iadd__", "an attribute and an item"): """
class P: pass
p = P()
p.n, items = made('__iadd__', 9)(), [made('__iadd__', 8)()]
p.n += 1
items[0] += 1
result = p.n, items
""",
    ("__new__", "a call of the class"): """
class A:
    def __new__(cls, *args):
        hit("new", args)
        return object.__new__(cls)
    def __init__(self, *args): hit("init", args)
A(1)
result = type(A(2)).__name__
""",
    ("__new__", "another object comes back"): """
class A:
    def __new__(cls): return 5
    def __init__(self): hit("init")
result = A()
""",
    ("__init__", "a call of the class"): """
class A:
    def __init__(self, a, *, b=2): hit("init", a, b)
A(1, b=3)
result = None
""",
    ("__init__", "it returns a value"): """
class A:
    def __init__(self): return 5
A()
result = None
""",
    ("__del__", "the last name goes"): """
class A:
    def __del__(self): hit("del")
o = A()
o = None
result = None
""",
    ("__init_subclass__", "a subclass with an argument"): """
class A:
    def __init_subclass__(cls, /, tag=None, **others): hit(cls.__name__, tag, others)
class B(A, tag=3): pass
class C(B): pass
result = None
""",
    ("__set_name__", "the class is made"): """
class D:
    def __set_name__(self, owner, name): hit(owner.__name__, name)
class A:
    x = D()
result = None
""",
    ("__get__", "read through the object and the class"): """
class D:
    def __get__(self, item, owner=None):
        hit(item is None, owner.__name__)
        return 7
class A:
    x = D()
result = A().x, A.x, getattr(A(), 'x')
""",
    ("__set__", "an assignment"): """
class D:
    def __get__(self, item, owner=None): return 7
    def __set__(self, item, value): hit("set", value)
class A:
    x = D()
a = A()
a.x = 3
result = a.x
""",
    ("__delete__", "del"): """
class D:
    def __set__(self, item, value): pass
    def __delete__(self, item): hit("delete")
class A:
    x = D()
del A().x
result = None
""",
    ("__setattr__", "assignments, also in __init__"): """
class A:
    def __init__(self): self.a = 1
    def __setattr__(self, name, value):
        hit(name, value)
        super().__setattr__(name, value * 2)
o = A()
o.b = 3
o.b += 1
result = o.a, o.b
""",
    ("__delattr__", "del"): """
class A:
    def __delattr__(self, name): hit(name)
o = A()
o.a = 1
del o.a
result = o.a
""",
    ("__getattribute__", "an attribute that is there"): """
class A:
    size = 1
    def __getattribute__(self, name):
        hit(name)
        return super().__getattribute__(name) + 1
result = A().size
""",
    ("__getattr__", "it raises"): """
class A:
    def __getattr__(self, name):
        hit(name)
        raise AttributeError(name)
result = getattr(A(), 'q', 3), hasattr(A(), 'w')
""",
    ("__getattr__", "a module"): """
import hooked
result = hooked.zz, getattr(hooked, 'yy')
from hooked import xx
result += (xx,)
""",
    ("__dir__", "a module"): """
import hooked
result = dir(hooked)
""",
    ("__class_getitem__", "a class with brackets"): """
class A:
    def __class_getitem__(cls, item): hit(cls.__name__, item); return 5
result = A[int], A[1, 2]
""",
    ("__mro_entries__", "a base that is no class"): """
class A:
    def __mro_entries__(self, bases): hit("entries"); return (Exception,)
class B(A()): pass
result = B.__mro__[1].__name__
""",
    ("__prepare__", "a metaclass"): """
class M(type):
    @classmethod
    def __prepare__(cls, name, bases): hit(name); return {'given': 1}
class A(metaclass=M): pass
result = A.given
""",
    ("__instancecheck__", "a metaclass"): """
class M(type):
    def __instancecheck__(cls, item): hit("check"); return True
class A(metaclass=M): pass
result = isinstance(1, A)
""",
    ("__subclasscheck__", "a metaclass"): """
class M(type):
    def __subclasscheck__(cls, item): hit("check"); return True
class A(metaclass=M): pass
result = issubclass(int, A)
""",
    ("__call__", "a metaclass"): """
class M(type):
    def __call__(cls, *args): hit("call"); return 5
class A(metaclass=M): pass
result = A()
""",
    ("__slots__", "an attribute without a slot"): """
class A:
    __slots__ = ('a',)
o = A()
o.a = 1
o.b = 2
result = o.b
""",
    ("__slots__", "no __dict__"): """
class A:
    __slots__ = ('a',)
result = hasattr(A(), '__dict__')
""",
    ("__match_args__", "a pattern with places"): """
class A:
    __match_args__ = ('a', 'b')
    def __init__(self): self.a, self.b = 1, 2
match A():
    case A(x, y): result = x, y
""",
    ("__hash__", "None"): """
class A:
    __hash__ = None
result = {A()}
""",
    ("__iter__", "None"): """
class A:
    __iter__ = None
    def __getitem__(self, index): return 1
result = list(A())
""",
    ("__contains__", "None"): """
class A:
    __contains__ = None
    def __iter__(self): return iter([1])
result = 1 in A()
""",
    ("__reversed__", "None"): """
class A:
    __reversed__ = None
    def __len__(self): return 1
    def __getitem__(self, index): return 1
result = reversed(A())
""",
    ("__getitem__", "a loop, in and reversed()"): """
class A:
    def __getitem__(self, index):
        hit(index)
        if index > 2: raise IndexError
        return index
    def __len__(self): return 3
result = list(A()), 2 in A(), list(reversed(A())), [*A()]
""",
    ("__next__", "a loop, next() and unpacking"): """
class A:
    def __init__(self): self.n = 0
    def __iter__(self): return self
    def __next__(self):
        self.n += 1
        hit(self.n)
        if self.n > 2: raise StopIteration
        return self.n
a, b = A()
result = [n for n in A()], next(A()), a, b
""",
    ("__missing__", "a subclass of dict"): """
class A(dict):
    def __missing__(self, key): hit(key); return 7
o = A(a=1)
result = o['z'], o['a'], o.get('q'), 'z' in o
""",
    ("__getitem__", "a subclass of dict"): """
class A(dict):
    def __getitem__(self, key): hit(key); return 7
o = A(a=1)
result = o['a'], o.get('a'), list(o.values())
""",
    ("__setitem__", "a subclass of dict"): """
class A(dict):
    def __setitem__(self, key, value): hit(key); super().__setitem__(key, value)
o = A(a=1)
o['b'] = 2
o.update(c=3)
result = len(o)
""",
    ("__enter__", "with"): """
class A:
    def __enter__(self): hit("enter"); return 4
    def __exit__(self, *error): return None
with A() as x: pass
result = x
""",
    ("__exit__", "with and an error"): """
class A:
    def __enter__(self): return self
    def __exit__(self, kind, error, traceback): hit(kind and kind.__name__, repr(error), traceback is not None); return True
with A(): 1 / 0
with A(): pass
for n in [1]:
    with A(): break
result = None
""",
    ("__await__", "await"): """
class A:
    def __await__(self): hit("await"); return iter([])
async def work(): return await A()
try: work().send(None)
except StopIteration as end: result = end.value
""",
    ("__aiter__", "async for"): """
class A:
    def __aiter__(self): hit("aiter"); return self
    async def __anext__(self): raise StopAsyncIteration
async def work():
    async for item in A(): pass
try: work().send(None)
except StopIteration: result = None
""",
    ("__anext__", "async for"): """
class A:
    def __aiter__(self): return self
    async def __anext__(self): hit("anext"); raise StopAsyncIteration
async def work():
    async for item in A(): pass
try: work().send(None)
except StopIteration: result = None
""",
    ("__aenter__", "async with"): """
class A:
    async def __aenter__(self): hit("aenter")
    async def __aexit__(self, *error): pass
async def work():
    async with A(): pass
try: work().send(None)
except StopIteration: result = None
""",
    ("__aexit__", "async with"): """
class A:
    async def __aenter__(self): pass
    async def __aexit__(self, *error): hit("aexit")
async def work():
    async with A(): pass
try: work().send(None)
except StopIteration: result = None
""",
    ("__release_buffer__", "the view is released"): """
class A:
    def __buffer__(self, flags): return memoryview(b'ab')
    def __release_buffer__(self, view): hit("release")
view = memoryview(A())
view.release()
result = None
""",
    ("__add__", "NotImplemented, then the other side"): """
class A:
    def __add__(self, other): hit("add"); return NotImplemented
    def __radd__(self, other): hit("radd"); return 'r'
class B(A):
    def __radd__(self, other): hit("B.radd"); return 'b'
class C:
    def __radd__(self, other): hit("C.radd"); return 'c'
result = A() + B(), A() + C()
""",
    ("__eq__", "NotImplemented on both sides"): """
class A:
    def __eq__(self, other): hit("eq"); return NotImplemented
result = A() == A(), A() != 1
""",
    ("__str__", "an exception"): """
class A(Exception):
    def __str__(self): hit("str"); return 'mine'
try: raise A(1)
except A as error: result = f'{error}', repr(error), error.args
""",
    ("__len__", "only on the object"): """
class A:
    def __len__(self): return 1
o = A()
o.__len__ = lambda: 5
result = len(o)
""",
    ("__len__", "added to the class later"): """
class A: pass
A.__len__ = lambda self: 8
result = len(A())
""",
    ("__reduce__", "copy, deepcopy and pickle"): """
class A:
    def __init__(self, x): self.x = x
    def __reduce__(self): return A, (self.x + 1,)
globals()['A'] = A
for name, work in WAYS: hit(name, work(A(1)).x)
result = None
""",
    ("__reduce__", "with a state"): """
class A:
    def __init__(self, x): self.x = x
    def __reduce__(self): return A, (self.x,), {'x': 50}
for name, work in WAYS: hit(name, work(A(1)).x)
result = None
""",
    ("__reduce_ex__", "copy, deepcopy and pickle"): """
class A:
    def __init__(self, x): self.x = x
    def __reduce_ex__(self, protocol): return A, (self.x + 1,)
for name, work in WAYS: hit(name, work(A(1)).x)
result = None
""",
    ("__getstate__", "copy, deepcopy and pickle"): """
class A:
    def __getstate__(self): return {'a': 1}
for name, work in WAYS:
    o = A()
    o.a, o.b = 5, 6
    hit(name, vars(work(o)) == {'a': 1})
result = None
""",
    ("__setstate__", "copy, deepcopy and pickle"): """
class A:
    def __setstate__(self, state): self.b = state['a'] + 1
for name, work in WAYS:
    o = A()
    o.a = 5
    hit(name, vars(work(o)) == {'b': 6})
result = None
""",
    ("__getnewargs__", "copy, deepcopy and pickle"): """
class A:
    def __new__(cls, *args):
        o = object.__new__(cls)
        o.n = len(args)
        return o
    def __getnewargs__(self): return 1, 2
    def __getstate__(self): return None
for name, work in WAYS: hit(name, work(A()).n)
result = None
""",
    ("__getnewargs_ex__", "copy, deepcopy and pickle"): """
class A:
    def __new__(cls, *, key=0):
        o = object.__new__(cls)
        o.n = key
        return o
    def __getnewargs_ex__(self): return (), {'key': 4}
    def __getstate__(self): return None
for name, work in WAYS: hit(name, work(A()).n)
result = None
""",
    ("__post_init__", "a dataclass"): """
from dataclasses import InitVar, dataclass
@dataclass
class A:
    a: int
    b: InitVar[int] = 2
    def __post_init__(self, b): hit(self.a, b)
A(1)
A(1, 5)
result = None
""",
    ("__subclasshook__", "isinstance() and issubclass()"): """
import abc
class A(abc.ABC):
    @classmethod
    def __subclasshook__(cls, other): hit(other.__name__); return True
result = isinstance(1, A), issubclass(str, A)
""",
    ("__isabstractmethod__", "a descriptor of its own"): """
import abc
class D:
    __isabstractmethod__ = True
class A(abc.ABC):
    x = D()
result = A() is None
""",
    ("__conform__", "a value for sqlite3"): """
import sqlite3
class A:
    def __conform__(self, protocol): hit(protocol is sqlite3.PrepareProtocol); return 'text'
result = sqlite3.connect(':memory:').execute('select ?', (A(),)).fetchone()
""",
    ("__wrapped__", "inspect.signature()"): """
import functools, inspect
def inner(a, b=1): pass
@functools.wraps(inner)
def outer(*args): pass
result = str(inspect.signature(outer)), outer.__wrapped__ is inner
""",
    ("__signature__", "inspect.signature()"): """
import inspect
def work(a, b=1): pass
def other(x): pass
other.__signature__ = inspect.signature(work)
result = str(inspect.signature(other))
""",
    ("_missing_", "a value that no member has"): """
import enum
class A(enum.Enum):
    ONE = 1
    @classmethod
    def _missing_(cls, value): hit(value); return cls.ONE
result = A(5).name
""",
    ("_generate_next_value_", "auto()"): """
import enum
class A(enum.Enum):
    def _generate_next_value_(name, start, count, last): hit(name, start, count, last); return name.lower()
    ONE = enum.auto()
    TWO = enum.auto()
result = [item.value for item in A]
""",
    ("_ignore_", "names that are no members"): """
import enum
class A(enum.Enum):
    _ignore_ = ['helper']
    helper = 5
    ONE = 1
result = [item.name for item in A], hasattr(A, 'helper')
""",
    ("_order_", "a wrong order"): """
import enum
class A(enum.Enum):
    _order_ = 'TWO ONE'
    ONE = 1
    TWO = 2
result = [item.name for item in A]
""",
}

# Hooks that Kipferl does not call as CPython does: the state, the reason, and the hooks. A hook alone means every way to reach it, otherwise
# `hook: way`. Then the cases that show it, if there are any. The gate fails for one that is missing here, and for one that is right again. See `run.py hooks`.
KNOWN = [
    ("different", "`__del__` never runs, so what a class cleans up there stays. Use `with` or `try` and `finally`", ["__del__"], ["language/finalizer"]),
    ("different", "__slots__ is ignored: every name can be assigned, and the object has a __dict__", ["__slots__"], ["language/slots"]),
    ("different", "reading, setting and deleting an attribute never asks the class", [
        "__setattr__", "__getattribute__: an attribute that is there", "__getattribute__: getattr(o, 'zz', 1)", "__getattribute__: hasattr(o, 'zz')"],
        ["builtins/setattr_override", "builtins/delattr_override", "builtins/getattribute_override"]),
    ("refused", "reading, setting and deleting an attribute never asks the class", ["__delattr__", "__getattribute__: o.zz"]),
    ("different", "descriptors are never called: the attribute is the descriptor object", ["__get__", "__set__"], ["language/descriptors", "language/descriptor_without_set"]),
    ("refused", "descriptors are never called: the attribute is the descriptor object", ["__delete__"]),
    ("different", "copy and pickle take all attributes and never ask the object for its state", [
        "__reduce__: copy, deepcopy and pickle", "__reduce_ex__", "__getstate__", "__setstate__", "__getnewargs__", "__getnewargs_ex__"],
        ["copy/own_state", "pickle/own_state"]),
    ("refused", "pickle takes a function and its arguments from __reduce__, and no state", ["__reduce__: with a state"]),
    ("different", "inspect.signature() shows the function itself and not what the function says about itself", ["__wrapped__", "__signature__"]),
    ("different", "operator.length_hint() never asks the object and gives the default", ["__length_hint__"], ["operator/length_hint_method"]),
    ("different", "a hash of -1 stays -1. CPython needs -1 for errors and gives -2", ["__hash__: hash(o) (it returns -1)"], ["builtins/hash_of_minus_one"]),
    ("refused", "operator.index() takes only an int", ["__index__: operator.index(o)"]),
    ("refused", "complex() takes only numbers and text", ["__complex__"]),
    ("refused", "int() asks __int__ and __index__, and not __trunc__, which CPython deprecated", ["__trunc__: int(o)"]),
    ("refused", "pow() with three arguments takes only integers", ["__pow__: pow(o, 2, 3)"]),
    ("refused", "Kipferl has no sys.getsizeof()", ["__sizeof__"]),
    ("refused", "Kipferl has no metaclasses, so isinstance() and issubclass() take only a class", ["__instancecheck__", "__subclasscheck__", "__prepare__", "__call__: a metaclass"], ["builtins/class_metaclass"]),
    ("refused", "a base has to be a class", ["__mro_entries__"]),
    ("refused", "Kipferl has no memoryview", ["__buffer__", "__release_buffer__"]),
    ("refused", "Kipferl has no async functions", ["__await__", "__aiter__", "__anext__", "__aenter__", "__aexit__"], ["language/async_function"]),
    ("refused", "sqlite3 does not adapt other objects", ["__conform__"]),
]
