mod support;

use std::process::{Command, Output};
use support::cpython;

#[expect(
    clippy::expect_used,
    reason = "The regression harness must fail if the child runtime cannot be launched."
)]
fn run(source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .output()
        .expect("run runtime in an isolated process")
}

#[cfg(feature = "http")]
#[test]
fn invalid_http_timeouts_raise_python_errors_without_aborting_the_process() {
    // Finite values can overflow either Duration or the platform's Instant.
    // Validation happens before the request, so this never needs a server.
    let output = run(r"
from http.client import HTTPConnection
for timeout in [1e300, 1e19, float('inf'), float('nan'), -1.0]:
    try:
        HTTPConnection('127.0.0.1', 1, timeout).request('GET', '/')
        raise AssertionError('invalid timeout was accepted')
    except ValueError:
        pass
print('all timeout errors caught')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"all timeout errors caught\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn float_boundary_operations_match_cpython_and_preserve_python_errors() {
    let source = r"
import math
for value in [1e308, 5e-324, 2.2250738585072014e-308, 1.0, -1e308, -5e-324]:
    mantissa, exponent = math.frexp(value)
    assert 0.5 <= abs(mantissa) < 1.0
    assert math.ldexp(mantissa, exponent) == value
assert math.ldexp(0.5, 1024) == 8.98846567431158e307
assert math.ldexp(1e308, -1074) > 0.0
assert math.ldexp(1.0, -9223372036854775807) == 0.0
assert math.isnan(math.atanh(float('nan')))
for value in [-1.0, 1.0]:
    try:
        math.atanh(value)
        raise AssertionError('domain error was not raised')
    except ValueError:
        pass
try:
    math.ldexp(1.0, 1024)
    raise AssertionError('overflow was not raised')
except Exception:
    pass
print('float boundaries passed')
";
    let output = run(source);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"float boundaries passed\n");
    assert!(output.stderr.is_empty(), "{output:?}");
    let reference = Command::new(cpython())
        .args(["-c", source])
        .output()
        .expect("run CPython differential oracle");
    assert!(reference.status.success(), "{reference:?}");
    assert_eq!(output.stdout, reference.stdout);
}

#[test]
fn fractional_timestamps_round_down_before_the_unix_epoch() {
    let source = "import time\nassert tuple(time.gmtime(-0.25)) == (1969, 12, 31, 23, 59, 59, 2, 365, 0)\nassert tuple(time.gmtime(-1.25)) == (1969, 12, 31, 23, 59, 58, 2, 365, 0)\n";
    let output = run(source);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn native_callbacks_handle_reentrant_collection_mutations() {
    let output = run(r"
import heapq, itertools, copy
heap = []
class MutatingComparison:
    def __lt__(self, other):
        heap.clear()
        return False
heap.append(MutatingComparison())
try:
    heapq.heappush(heap, MutatingComparison())
    raise AssertionError('heap mutation was accepted')
except RuntimeError:
    pass
class RaisingComparison:
    def __lt__(self, other):
        heap.clear()
        raise ValueError('original comparison error')
heap = [RaisingComparison(), RaisingComparison()]
try:
    heapq.nsmallest(1, heap)
    raise AssertionError('comparison exception was lost')
except ValueError:
    pass
items = [1, 2, 3]
def predicate(value):
    items.clear()
    return True
assert list(itertools.takewhile(predicate, items)) == [1]
source_list = []
class ListHook:
    def __deepcopy__(self, memo):
        source_list.clear()
        return 'copied'
source_list.append(ListHook())
source_list.append('tail')
assert copy.deepcopy(source_list) == ['copied']
source_dict = {}
class DictHook:
    def __deepcopy__(self, memo):
        source_dict.clear()
        return 'copied'
source_dict['first'] = DictHook()
source_dict['second'] = 'tail'
try:
    copy.deepcopy(source_dict)
    raise AssertionError('dict mutation was accepted')
except RuntimeError as error:
    assert str(error) == 'dictionary changed size during iteration'
print('mutating callbacks handled')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"mutating callbacks handled\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn extreme_native_sizes_and_indices_raise_catchable_errors() {
    let output = run(r"
import itertools, struct
try:
    struct.pack('<f', 1e300)
    raise AssertionError('float overflow was accepted')
except OverflowError:
    pass
try:
    bytearray(9223372036854775807)
    raise AssertionError('huge allocation was accepted')
except ValueError:
    pass
try:
    itertools.islice([1], -9223372036854775807, 1)
    raise AssertionError('negative slice was accepted')
except ValueError:
    pass
print('extreme inputs rejected')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"extreme inputs rejected\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn regex_replacements_preserve_utf8_after_escaped_characters() {
    let source = r"
import re
assert re.sub('x', '\\μtail', 'x') == '\\μtail'
assert re.sub('(x)', 'μ\\1é', 'x') == 'μxé'
assert re.sub('x', '\\n', 'x') == '\n'
print('unicode replacement passed')
";
    let output = run(source);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"unicode replacement passed\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

// PocketPy 2.2 registers `stdc` (malloc, free, memcpy, raw reads and writes by
// integer address) and `gc.untrack`, after which a collection frees objects the
// untracked container still references. Scripts can reach neither, nor
// `gc.setup_debug_callback`, whose raising callback aborts the process.
#[test]
fn raw_memory_and_gc_untracking_are_not_scriptable() {
    let output = run(r"
import sys
try:
    import stdc
    raise AssertionError('stdc was importable')
except ImportError as error:
    print(error)
assert 'stdc' not in sys.modules
import gc
assert not hasattr(gc, 'untrack') and not hasattr(gc, 'track')
assert not hasattr(gc, 'setup_debug_callback')
items = [[1, 2, 3] for _ in range(5)]
assert gc.is_tracked(items)
gc.collect()
junk = [[9, 9, 9, 9] for _ in range(1000)]
assert items[0] == [1, 2, 3] and items[4] == [1, 2, 3]
print('raw memory access stays unavailable')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        b"No module named 'stdc'\nraw memory access stays unavailable\n"
    );
    assert!(output.stderr.is_empty(), "{output:?}");
}

// `pkpy.TValue[int].__new__(list, address)` built a list whose object pointer
// was the given integer, so any list operation read or wrote that address.
// Neither `TValue` nor `stdc` (nor its `Memory` and typed pointer classes) is
// created at all, so none can be reached through imports, `object.__subclasses__`,
// `type()`, or `__class__`, and `pickle.loads` rejects raw pointer payloads as
// well as reserved/unloaded type slots.
#[test]
fn forged_values_are_not_scriptable() {
    let output = run(r"
import pkpy, pickle, sys

assert not hasattr(pkpy, 'TValue')

# `stdc` must not be importable by any import mechanism or present in sys.modules.
def do_import_stmt():
    import stdc
    return stdc

for loader in (do_import_stmt, lambda: __import__('stdc'), lambda: __import__('stdc', {}, {}, ['Memory'])):
    try:
        loader()
        raise AssertionError('stdc was importable')
    except ImportError:
        pass
assert 'stdc' not in sys.modules

# Walk the entire reachable class graph from `object` (plus types of loaded
# modules/builtins via `type()` and `__class__`) to verify neither `TValue*`
# nor `stdc`'s `Memory` / raw C pointer classes exist anywhere in the VM.
seen = set()
stack = [object, type(object), type(object()), type(type)]
for mod in list(sys.modules.values()):
    stack.append(type(mod))
    cls_attr = getattr(mod, '__class__', None)
    if isinstance(cls_attr, type):
        stack.append(cls_attr)
_builtins = __import__('builtins')
for attr in dir(_builtins):
    obj = getattr(_builtins, attr)
    stack.append(type(obj))
    cls_attr = getattr(obj, '__class__', None)
    if isinstance(cls_attr, type):
        stack.append(cls_attr)
    if isinstance(obj, type):
        stack.append(obj)
while stack:
    cls = stack.pop()
    if cls in seen:
        continue
    seen.add(cls)
    for sub in type.__subclasses__(cls):
        if sub not in seen:
            stack.append(sub)

stdc_names = {
    'Memory', 'Char', 'UChar', 'Short', 'UShort', 'Int', 'UInt',
    'Long', 'ULong', 'LongLong', 'ULongLong', 'Float', 'Double',
    'Pointer', 'Bool',
}
bad_tvalue = [c.__name__ for c in seen if c.__name__.startswith('TValue')]
assert not bad_tvalue, bad_tvalue
bad_stdc = [
    c.__name__ for c in seen
    if c.__name__ in stdc_names and getattr(c, '__module__', None) in ('stdc', None)
]
assert not bad_stdc, bad_stdc
assert not [c for c in seen if c.__name__ == 'Memory'], seen

# Crafted pickles in the format of older versions: raw forged pointers, malformed
# headers/streams, and pickles targeting reserved NULL `stdc` type indices or
# unloaded `vmath` type slots.
forged = b'PK99(list)\n0\n*' + bytes([99, 0, 1, 0, 0, 0, 0, 0, 16] + [0] * 15) + b'-'
forged_stdc_slot = b'PK\n0\n\x1f\x2c\x00-'
forged_unloaded_vmath = b'PK\n0\n*' + bytes([55, 0, 0, 0, 0, 0, 0, 0, 0] + [0] * 15) + b'-'
for data in [forged, b'PK\n0\n\x1f\x15\x7f-', b'PK\n1\n\x00\x05-', b'PK\n0\n\x1d\x08ab',
             b'PK1(' + b'x' * 300 + b'.y)\n0\n-', b'PK\n0\n' + b'\x03' * 20000 + b'-',
             b'PK\n0\n\x27\x17\x00\x00\x00\x01\x06-', forged_stdc_slot, forged_unloaded_vmath]:
    try:
        pickle.loads(data)
        raise AssertionError('malformed pickle was accepted')
    except pickle.UnpicklingError:
        pass
# Pickles that ask for objects without their constructor, or give a state or
# items to values that have none.
new = lambda module, name: b'\x80\x02c' + module + b'\n' + name + b'\n)\x81'
for data in [new(b'_io', b'FileIO') + b'.', new(b're', b'Pattern') + b'.',
             new(b'builtins', b'len') + b'.', new(b'array2d', b'array2d') + b'.', b'K\x01}b.', b'c__builtin__\nlen\n}b.',
             b'K\x01(K\x02e.', b'K\x01K\x02K\x03s.', b'K\x01K\x02R.', b'c__builtin__\nint\nK\x02R.',
             b'\x80\x04K\x01(K\x02\x90.', b'r\xff\xff\xff\x7f.', b'Nr\xff\xff\xff\x7f0j\xfe\xff\xff\x7f.']:
    try:
        repr(pickle.loads(data))
        raise AssertionError('malformed pickle was accepted: %r' % data)
    except (pickle.UnpicklingError, TypeError, AttributeError, ImportError):
        pass
# A Random without __init__ is not seeded. It works and gives zeros, as in CPython.
assert pickle.loads(new(b'_random', b'Random') + b'.').random() == 0
class Point:
    def __init__(self, x):
        self.x = x
value = [1, 2.5, True, None, 'text', b'raw', (1, 2), {'k': [3]}, Point(4)]
copy = pickle.loads(pickle.dumps(value))
assert copy[:8] == value[:8] and copy[8].x == 4
import array2d
grid = array2d.array2d(2, 1, 'ab')
grid[1, 0] = 3
assert pickle.loads(pickle.dumps(grid)).tolist() == grid.tolist()
print('value forging stays unavailable')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"value forging stays unavailable\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

// The engine's own pickle format crashed when it read a type whose module was not
// imported yet.
#[test]
fn pickles_import_the_module_of_their_values() {
    let output = run(r"
import array2d, pickle, vmath
grid = array2d.array2d(2, 1, 'ab')
grid[1, 0] = [grid]
matrix = vmath.mat3x3(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0)
for value in (grid, vmath.vec2(1.5, 2.0), vmath.vec4i(1, 2, 3, 4), vmath.color32(1, 2, 3, 4), matrix):
    for protocol in range(6):
        data = pickle.dumps(value, protocol)
        assert protocol or str(pickle.loads(data)) == str(value)
        print(data.hex())
");
    assert!(output.status.success(), "{output:?}");
    let pickles = String::from_utf8(output.stdout).expect("hexadecimal digits");
    assert_eq!(pickles.lines().count(), 30);
    for data in pickles.lines() {
        let output = run(&format!(
            "import pickle; print(type(pickle.loads(bytes.fromhex('{data}'))).__name__)"
        ));
        assert!(output.status.success(), "{data}: {output:?}");
    }
}

// `isinstance()` reads `__class__` only from objects whose class can answer for itself.
#[test]
fn isinstance_asks_a_class_with_its_own_attribute_hook() {
    let output = run(r"
class Real:
    pass
class Proxy:
    def __getattribute__(self, name):
        return Real if name == '__class__' else object.__getattribute__(self, name)
class Inherited(Proxy):
    pass
for value in (Proxy(), Inherited()):
    assert isinstance(value, Real) and isinstance(value, (int, Real)) and isinstance(value, Proxy)
    assert not isinstance(value, int)
assert not isinstance(Real(), Proxy)
print('asked')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"asked\n");
}

// The published Kipferl 0.9.7 wrote the fixture with `pickle.dumps()`: a dict with a
// date and an object of the program. Its format copied values from memory, so there is
// no reader for it.
#[test]
fn a_pickle_of_kipferl_0_9_is_refused_with_advice() {
    let output = run(&format!(
        r"
import io, pickle, tempfile
with open('{}', 'rb') as file:
    OLD = file.read()
class Reader(pickle.Unpickler):
    def persistent_load(self, id):
        return 'object ' + id
def sources(data):
    yield io.BytesIO(data)
    with tempfile.TemporaryFile() as file:
        file.write(data)
        file.seek(0)
        yield file
def refused(load, *words):
    try:
        load()
    except pickle.UnpicklingError as error:
        for word in words:
            assert word in str(error), error
    else:
        raise AssertionError('loaded')
# The second one is dumps(b'ab') of 0.9.7, which needs no types.
for data in (OLD, b'PK\n1\n\x1e\x07ab\x01\x05-'):
    advice = 'written by Kipferl 0.9 or older', 'JSON'
    refused(lambda: pickle.loads(data), *advice)
    for file in sources(data):
        refused(lambda: pickle.load(file), *advice)
    # A file that cannot show what follows gives no advice here.
    for file, words in zip(sources(data), ((), advice)):
        refused(lambda: Reader(file).load(), *words)
# Such IDs are valid when an instruction follows the line.
for data, value in ((b'PK\n.', 'object K'), (b'PK\n0PK(1)\n.', 'object K(1)'), (b'PK\n2.', 'object K')):
    for file in sources(data):
        assert Reader(file).load() == value
    for file in sources(data):
        refused(lambda: pickle.load(file), 'persistent id')
print('advice')
",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/pickle_0_9_7.pkl"
        )
    ));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"advice\n");
}

// C methods and constructors trusted their first argument's type: `dict.clear([1])`
// read a list as a dict, `dict.__new__(list)` made a list with a dict's payload, and
// a class could borrow another type's C magic method. Each now raises TypeError.
#[test]
fn native_methods_reject_foreign_receivers() {
    let output = run(r"
import random, io, enum, array2d
class Borrowed(dict):
    __getitem__ = list.__getitem__
    __setitem__ = list.__setitem__
    __len__ = list.__len__
def borrowed_set():
    Borrowed()[0] = 1
calls = [lambda: dict.clear([1]), lambda: dict.__len__([1]), lambda: list.__len__({}),
         lambda: str.upper(5), lambda: list.sort({}), lambda: random._Generator.shuffle([], [1]),
         lambda: bytearray.__len__([]), lambda: bytearray.__setitem__([], 0, 1),
         lambda: dict.__new__(list), lambda: BaseException.__new__(list),
         lambda: random.Random.__new__(list), lambda: enum.Enum.__new__(list),
         lambda: io.FileIO.__new__(list, 'x', 'r'), lambda: array2d.chunked_array2d.__new__(list, 2),
         lambda: dict.__new__(5), lambda: Borrowed()[0], borrowed_set, lambda: len(Borrowed()),
         lambda: sorted([[1], [2]], key=dict.__len__)]
for call in calls:
    try:
        call()
        raise AssertionError('foreign receiver was accepted')
    except TypeError:
        pass
class Child(dict):
    pass
child = dict.__new__(Child)
child['a'] = 1
assert dict.__len__(child) == 1 and isinstance(child, Child)
assert list.__len__([1, 2]) == 2 and int.__add__(2, 1) == 3
print(len(calls), 'foreign receivers rejected')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"19 foreign receivers rejected\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

// PocketPy sizes strings and array2d storage with C ints: a repetition count or
// dimensions whose product overflows allocated too little and wrote past it.
#[test]
fn oversized_repetitions_and_grids_raise_instead_of_overflowing() {
    let output = run(r"
import array2d
for build in [lambda: 'a' * (2**32 + 1), lambda: 'ab' * (2**31 + 1), lambda: 'xyz' * 2**62,
              lambda: 'a' * (2**31 - 1),
              lambda: array2d.array2d(65536, 65537, lambda pos: 0),
              lambda: array2d.array2d(65536, 32768), lambda: array2d.array2d(2**32 + 1, 1),
              lambda: array2d.array2d(178956971, 1), lambda: array2d.array2d(1, 89478486)]:
    try:
        build()
        raise AssertionError('oversized result was accepted')
    except ValueError as error:
        print(error)
assert '' * 2**62 == '' and 'ab' * 3 == 'ababab' and 'a' * -1 == ''
assert array2d.array2d(3, 2, 7).numel == 6
print('sizes checked')
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        b"repeated string is too long\nrepeated string is too long\nrepeated string is too long\n\
repeated string is too long\narray2d() dimensions are too large\n\
array2d() dimensions are too large\narray2d() dimensions are too large\n\
array2d() dimensions are too large\narray2d() dimensions are too large\nsizes checked\n"
    );
    assert!(output.stderr.is_empty(), "{output:?}");
}

// Integers are 64-bit: a result that does not fit raises OverflowError instead
// of wrapping, and shifts follow Python for every count instead of C's
// undefined ones.
#[test]
fn integer_overflow_raises_and_shifts_are_defined() {
    let output = run(r"
import math
big = 2**62
m = -2**62 * 2
for expression in ['big * 4', 'big + big', '-big - big - 2', '2**63', '-m', 'abs(m)',
                   'm // -1', 'divmod(m, -1)', '1 << 63', '1 << 64', '3 << 100',
                   'int(\'9223372036854775808\')', 'sum([2**62, 2**62])',
                   'True + (big - 1 + big)', '(big - 1 + big) + True', 'm - True',
                   'True - m', 'sum([big - 1 + big, True])', 'math.gcd(m, m)', 'math.gcd(m, 0)',
                   'round(big - 1 + big, -19)']:
    try:
        eval(expression)
        print(expression, 'did not overflow')
    except OverflowError as error:
        pass
print(-big - big, m % -1, m // 2, divmod(m, 7), -1 << 63, 0 << 100)
print(-1 >> 100, 5 >> 64, -8 >> 1, 1 << 0, 1 << 62)
print(m.bit_length(), math.gcd(m, 6), True * (big - 1 + big), issubclass(OverflowError, ArithmeticError))
for expression in ['1 << -1', '1 >> -1']:
    try:
        eval(expression)
    except ValueError as error:
        print(error)
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "-9223372036854775808 0 -4611686018427387904 (-1317624576693539402, 6) \
-9223372036854775808 0\n\
-1 0 -4 1 4611686018427387904\n\
64 2 9223372036854775807 True\n\
negative shift count\nnegative shift count\n"
    );
    assert!(output.stderr.is_empty(), "{output:?}");
}

// Each way out of a try statement compiles its finally clause again, so clauses
// nested inside clauses double the code per level, and long jumps did not fit
// their 16-bit offsets: both aborted the process instead of raising SyntaxError.
#[test]
fn oversized_code_raises_syntax_errors_instead_of_aborting() {
    let output = run(r"
def nested(depth):
    lines = ['def f():', '    x = 0']
    for level in range(depth):
        lines.append('    ' * (level + 1) + 'try:')
        lines.append('    ' * (level + 2) + 'x += 1')
        lines.append('    ' * (level + 1) + 'finally:')
    lines.append('    ' * (depth + 1) + 'return x')
    return '\n'.join(lines)
for depth in [10, 11, 18]:
    scope = {}
    try:
        exec(nested(depth), scope)
        print(depth, scope['f']())
    except SyntaxError as error:
        print(depth, 'code is too large to compile' in str(error))
scope = {}
try:
    exec('def g(x):\n    if x:\n' + '        x = x + 1\n' * 20000 + '    return x\n', scope)
    print(scope['g'](1))
except SyntaxError as error:
    print('code is too large to compile' in str(error))
exec('total = 0\n' + 'total = total + 1\n' * 40000, scope)
print(scope['total'])
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"10 10\n11 11\n18 True\nTrue\n40000\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

// Superseded returns used to stay on the value stack, and building a dict kept
// pointers into containers that a key's __hash__ could free or overwrite.
#[test]
fn finally_overrides_and_hostile_dict_keys_keep_memory_intact() {
    let output = run(r"
# break/continue/return overrides repeated many times: a leak would overflow the value stack
def spin(n):
    total = 0
    for i in range(n):
        for j in range(3):
            try:
                try:
                    return j
                finally:
                    if j == 0:
                        continue
                    break
            finally:
                total += 1
    return total
print(spin(20000))
class M:
    def __enter__(self): return self
    def __exit__(self, *a): return False
def nested_with(n):
    count = 0
    for i in range(n):
        with M():
            with M():
                try:
                    return 1
                finally:
                    count += 1
                    continue
    return count
print(nested_with(20000))
# dict hostile keys mutating the source repeatedly
class Evil:
    def __init__(self, src, n): self.src = src; self.n = n
    def __hash__(self):
        self.src.clear()
        for i in range(64):
            self.src[('f', self.n, i)] = [i] * 8
        return self.n
    def __eq__(self, other): return self is other
for round_ in range(10):
    src = {}
    for i in range(40):
        src[Evil(src, i)] = list(range(i))
    a = dict(src); b = src | {}; c = {**src}; d = {}; d.update(src)
print('dicts survived')
class PairMutator:
    def __init__(self, pair): self.pair = pair
    def __hash__(self):
        self.pair.clear()
        self.pair.extend([object() for _ in range(200)])
        return 1
    def __eq__(self, other): return self is other
for _ in range(100):
    pair = []
    pair.extend([PairMutator(pair), 'v'])
    dict([pair])
class MapMut:
    def __init__(self): self.d = {i: i for i in range(50)}
    def keys(self): return list(self.d.keys())
    def __getitem__(self, k):
        self.d.clear()
        return (k, k)
for _ in range(100):
    dict(MapMut()); {**MapMut()}
print(dict.fromkeys([(i, i) for i in range(1000)]) == {(i, i): None for i in range(1000)})
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"40000\n20000\ndicts survived\nTrue\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}
