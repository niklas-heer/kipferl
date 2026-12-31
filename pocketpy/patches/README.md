## PocketPy vendor patchset (Kipferl)

PocketPy is vendored as an amalgamated `pocketpy/vendor/pocketpy.c` + `pocketpy/vendor/pocketpy.h`.
For Kipferl CPython-compatibility, we maintain a small patchset that must be re-applied after updating PocketPy.

### Apply

From repo root:

```bash
./scripts/apply-pocketpy-patches.sh
```

Run the script on the original `pocketpy.c` of a release. It cannot continue on a
partly patched file, because later patches change the lines of earlier ones.

Patches in this directory change `pocketpy.c` only, because the verification
replays them on the upstream `pocketpy.c`. Changes to `pocketpy.h` are in
`header/`. After a PocketPy update, apply those with
`git apply pocketpy/patches/header/*.patch`.

### Verify

```bash
python3 scripts/verify-pocketpy-patches.py
python3 scripts/verify-pocketpy-patches.py --check-upstream
```

Verification checks the manifest and `kipferl patch:` anchors in
`pocketpy/vendor/pocketpy.c`. With `--check-upstream`, it downloads pristine
upstream `pocketpy.c` for the recorded `pocketpy/POCKETPY_VERSION`, replays the
ordered patches, and compares the result byte for byte with the vendored file.

### Package syntax compatibility patches

`0005-trailing-commas.patch` accepts trailing commas in parenthesized
`from ... import (...)` lists and function/lambda parameters, including
`*args` and `**kwargs`. Empty import lists, double commas, unparenthesized
trailing import commas, and parameters after `**kwargs` remain errors.
PocketPy 2.2 accepts a trailing comma in `def` parameter lists and drops
newlines inside brackets itself, so the patch only adds the lambda terminator
and the parenthesized from-import case.

`0006-adjacent-literals.patch` combines adjacent plain strings and bytes at
compile time, including default values. It preserves Unicode and embedded NUL
bytes, keeps string and bytes types separate, and ignores physical newlines
and comments only inside brackets. Default literal parentheses preserve the
distinction between grouping, an empty tuple, and a tuple with a trailing comma.
The existing four-element default-tuple limit remains. Adjacent combinations
involving f-strings remain unsupported; ordinary f-strings are unchanged.

Behavior and malformed-input regressions live in
`crates/kipferl-runtime/tests/language_literals.rs`, with CPython as the
comparison oracle. The adjacent-literal parser uses a single growing buffer
for each run and keeps token ownership intact during both successful and
failed compilation.

### Dotted import semantics

`0007-dotted-imports.patch` implements `import package.child` (bind the root),
`import package.child as alias` (bind the child attribute, with a cached-module
fallback), and parent initialization for `from package.child import name`.
Packages initialize before their children; successful children attach to their
parent, and repeated imports preserve deliberate parent-attribute changes.
Relative from-imports use the current module's package metadata. Native dotted
modules such as `os.path`, `urllib.parse`, and `xml.etree.ElementTree` keep their
registered identities. A regular package takes precedence over a same-named
`.py` file, reload keeps using the package initializer, and a plain module
cannot acquire filesystem children.

The dedicated `IMPORT_FROM` opcode keeps missing-submodule fallback separate
from ordinary attribute access, including circular imports. Modules expose full
`__name__`, `__package__`, `__file__`, and package `__path__` metadata. Failed
imports remove only the failed cache entry and preserve successful side-effect
imports. Module references have stable storage per import attempt; escaped
functions and classes keep the original globals across retries and collection.
Cache keys are interned so failed-module collection cannot invalidate them.

Python's `__import__` returns the root by default, or the leaf with a nonempty
positional fromlist. Package fromlists and `__all__` can load children; list
mutation during import does not leave stale C pointers. Nonzero `__import__`
levels remain explicitly unsupported: use a relative from-import statement.
`sys.modules` reflects loaded and loading modules and removes failed attempts;
arbitrary edits to that dictionary do not control the native import cache.
Namespace packages, custom import finders, and custom `__path__` search locations
are outside this patch.

Regression tests in `crates/kipferl-runtime/tests/dotted_imports.rs` construct
isolated local package trees and compare their behavior with CPython, including
failure retries, circular imports, shadowing, reexports, and retained objects.

PocketPy 2.2 rewrote the module system and now provides parts of this itself:
implicit parent imports, root binding for `import a.b`, full `__name__`, and a
`__package__` used for relative imports. The patch keeps that structure and adds
what upstream still lacks: the package flag (upstream gives a top-level module
its own name as `__package__`), parent attributes for children, failure
eviction with stable module identity, `IMPORT_FROM`, `sys.modules`, `__file__`
and `__path__`, package-before-module precedence, and `__import__` fromlists.
Upstream's ordinary `getattr` fallback that imported `module.name` on any
missing attribute is removed. Kipferl imports source files only: the `.pyc`
probes that 2.2 added are left out, so an import performs at most two file
lookups and never executes serialized bytecode found on disk.

### Math accuracy

PocketPy 2.2 replaced the C library's math with its own `dmath` routines
everywhere: `sqrt(x)` is `pow(x, 0.5)`, `pow` is `exp(y * log(x))`, `exp` and
`log` use short polynomial and spline approximations, `floor`/`ceil`/`trunc`
cast through `int64_t`, and large-argument trigonometric reduction is disabled.
`math.sqrt(9)`, `9 ** 0.5` and `math.pow(9, 0.5)` returned `2.9999999999999996`,
and `1e300 // 1.0` was undefined. `0008-libm-math.patch` keeps `dmath` only
when `PK_ENABLE_DETERMINISM` is set and otherwise delegates every approximated
function to the platform libm, as PocketPy 2.1 and CPython do. Exact helpers
(`fmod`, `modf`, `copysign`, `fabs`, the classification functions) stay shared.
It also computes `math.log(x, base)` as `log(x) / log(base)` like CPython, and
`math.floor`, `math.ceil` and `math.trunc`, which now return `int`, raise
`ValueError` for NaN, infinities and values outside 64-bit integers instead of
performing an undefined conversion (PocketPy has no `OverflowError`).
`int(x)` and `round(x)` reject the same values with the same messages; they
cast to `int64_t` directly in upstream, also in 2.1.3. `round(x, n)` returns
`x` unchanged when `x * 10**n` does not fit an `int64`, which covers NaN,
infinities, huge `x` and huge `n`; it previously looped `n` times.
`crates/kipferl-runtime/tests/float_math.rs` compares results bit for bit with
CPython.

### Memory-unsafe script APIs

PocketPy 2.2 adds two ways for a script to corrupt memory, and
`0009-unsafe-script-apis.patch` removes both so memory-unsafe operations stay
behind Kipferl's Rust FFI boundary:

- A `stdc` module with `malloc`, `free`, `memcpy` and raw reads and writes by
  integer address. Its types are predefined, so the VM still creates them, but
  the module is removed from the import cache. A local `stdc.py` still imports.
- `gc.track` and `gc.untrack`. An untracked container is kept but its children
  are not marked, so the next collection frees objects it still references and
  later reads see reused memory. CPython has neither function; `gc.is_tracked`
  remains.

The same patch also removes:

- `pkpy.TValue`, present since 2.1. Its constructors built a value of any type
  from a raw integer, so `pkpy.TValue[int].__new__(list, address)` gave a list
  whose object pointer was that address. Unpublishing the name was not enough:
  the concrete `TValue_int`, `TValue_float`, `TValue_vec2` and `TValue_vec2i`
  types stayed reachable through `object.__subclasses__()`, so the patch never
  creates them. The rest of `pkpy` stays.
- The methods of `stdc`'s memory types (`Int.read(address, offset)`, `write`,
  `array`, unchecked indexing). The types are still created, empty, because
  their indices are predefined, and they too are reachable through
  `__subclasses__()`; the module's functions are not bound either.
- `gc.setup_debug_callback`, new in 2.2. It runs a Python callback inside every
  collection and aborts the process when the callback raises, so a script
  error ended the process instead of raising.

### Traceback frames and the collector

Each caught exception records up to seven traceback frames. PocketPy fills
their `locals` and `globals` only while its debugger runs, yet the collector
marks both fields for every exception, so a collection read uninitialized
memory. This crashed Linux builds (SIGSEGV) and fails UBSan's bool check; it is
present in 2.1.3 as well. `0010-exception-frame-gc.patch` sets both to nil when
the debugger is off. `crates/kipferl-runtime/tests/ffi_stress.rs`, which the
sanitizer CI job runs, keeps hundreds of caught exceptions alive across
collections.

### Integer bounds

PocketPy's integers are C `int64_t`, and several operations reached
undefined behaviour from a script. These are present in 2.1.3 as well.
`0011-integer-bounds.patch` fixes the ones that corrupt memory or whose
result depends on the compiler:

- `str * n` sized the result with a C `int`, so `'a' * (2**32 + 1)` allocated
  one byte and kept writing past it. A result longer than
  `INT32_MAX` bytes raises `ValueError("repeated string is too long")`.
- `array2d(cols, rows)` multiplied its dimensions as `int`, so
  `array2d(65536, 65537, f)` allocated 65,536 cells and wrote past them. The
  cells are the object's slots, and the object's size in bytes, header
  included, is an `int` as well: `array2d(178956971, 1)` passed a check on the
  element count alone. Every array2d is now created through one check of its
  byte size, so `array2d()`, `fromlist`, the results of `map` and similar
  methods on views, and unpickling raise `ValueError` for dimensions that do
  not fit; views reject a `width * height` beyond `INT32_MAX`.
- The allocator itself (`ManagedHeap__gcnew`, behind `py_newobject`, strings,
  bytes and tuples) computes the object size in 64 bits and stops the process
  when it does not fit an `int` or the allocation fails, instead of wrapping
  to a short allocation. `py_newstrn` and `py_newbytes` stop on a negative
  length, which only a wrapped size computation produces. `str * n` raises
  `ValueError` before reaching that limit.
- Growing a vector past `INT32_MAX` elements stops the process instead of
  wrapping its capacity, and extending a vector or sorting a list computes byte
  offsets in `size_t`, which an `int` product overflowed from about 90 million
  list items.
- `<<` and `>>` used the count directly: negative counts raise
  `ValueError("negative shift count")` as in CPython, and counts of 64 or more
  give `0` (or `-1` for a negative operand shifted right).

- An empty `bytes` slice passed a null buffer to `memcpy`, which C leaves
  undefined even for zero bytes; GCC's UndefinedBehaviorSanitizer reports it.

Overflowing `+`, `-`, `*`, `**`, negation, `abs`, integer parsing and slice
arithmetic wraps in two's complement, which every build already did in
practice. `crates/pocketpy-sys/build.rs` compiles PocketPy with `-fwrapv` so
that this is defined rather than an accident of the optimizer, and the
sanitizers stop reporting it. Python code that needs integers beyond 64 bits
does not get them; that is unchanged. Patch `0019` (below) replaces the
silent wrap of arithmetic, parsing and left shifts with `OverflowError`.

### Receiver types of C methods

PocketPy's C methods read their first argument's userdata without checking
its type, relying on attribute lookup to pass an instance. Calling them through
the class bypassed that: `dict.clear([1])` treated a list as a dict,
`dict.__new__(list)` or `random.Random.__new__(list)` built a list with another
type's payload, and a class could borrow another type's C magic method
(`__getitem__ = list.__getitem__`), which the interpreter's fast paths then
called directly. Kipferl's own `py_bind` methods, such as `bytearray`'s, had
the same assumption. `0012-native-receiver-types.patch` records the owning type
when `py_bindmethod`, `py_bindmagic`, `py_bindproperty` or `py_bind` (for a
first parameter named `self`, or `cls` of `__new__`) binds a C function to a
type, and every call path checks it: the first argument must be an instance of
that type, or for `__new__` a subclass of it. A mismatch raises `TypeError`, as
in CPython. Instances and subclasses behave as before.

### Pickle input

`pickle.loads` trusted its input completely: reads were not bounded by the
data, memo indices and stack depths were not checked, a raw value (`PKL_TVALUE`
and array2d cells) could carry any type and pointer, and an object record could
name a native type. `0013-pickle-loads-validation.patch` bounds every read and
checks every operand. Raw values are accepted only for plain data types (`int`,
`float`, `bool`, `None`, `NotImplemented`, `...`, the vector types and
`color32`), object records only for Python classes, and a value of the wrong
kind, a short buffer or a too-deep stack raises `ValueError("invalid pickle
data")`. Pickles written by `pickle.dumps` load unchanged. Loading still calls
the functions a pickle names, as in CPython, so it is only for trusted data.

### try, finally and with cleanup

PocketPy 2.2 rejects `finally` ("finally clause is not supported yet") and
`else` after `except`. `0014-try-else-finally.patch` compiles both. The `else`
clause runs after the try body completes without an exception, outside the
handlers, so its own exceptions skip them. A `finally` clause protects the whole
statement, `except` and `else` included: an exception that leaves the statement
runs the clause and is re-raised, unless the clause itself raises, returns,
breaks or continues. A `try` may have `finally` without `except`.

`break`, `continue` and `return` that leave a `finally`-protected block run its
clause, innermost first, before transferring control. The compiler locates the
clause's tokens before compiling the body and compiles the clause again at each
such exit, as well as once for normal completion and once for the exception
path, so no new opcode or runtime state is needed. A `return` value stays on the
stack while the clauses run. A `break`, `continue` or `return` inside such a
clause supersedes the pending return: the compiler records which blocks each
inline clause opened and discards the waiting value as the new exit leaves
the clause, so neither the value stack grows nor `OP_WITH_EXIT` mistakes a
value for its manager. A sibling exit compiled after such an exit sees the
waiting values as they were before it, not ones an enclosing exit had already
discarded, which would pop a loop iterator instead. The same unwinding calls `__exit__` for every `with`
block that `break`, `continue` or `return` leaves; upstream only discarded the
manager, so `with open(...) as f: return f.read()` never closed the file.
A `return` that leaves no `finally` or `with` block compiles exactly as before.

Compiling a clause once per exit doubles the code with every `finally` nested
inside another clause, so more than ten such levels raise `SyntaxError: too
deeply nested try/finally`. A jump whose offset no longer fits PocketPy's
16 bits, which such code or any very long function reaches, raises
`SyntaxError: code is too large to compile` instead of aborting the process.

A bare `raise` inside a `finally` clause re-raises the exception the clause
is handling. Outside the handler's own block (in a block nested in a handler
or a clause, or in the copy of a clause compiled for normal completion) it
finds the innermost exception being handled when it runs, below any `try`
statements entered since, which may still catch it, and raises `RuntimeError:
No active exception to reraise` when there is none. A function called while
an exception is being handled sees it too, like CPython's thread-wide handled
exception: when its own frame handles none, the search continues through the
calling frames, innermost first, so `def reraiser(): raise` called from an
`except` block or a `finally` clause re-raises that exception. Upstream
rejected such a `raise` at compile time.

Not covered: a generator that is never exhausted does not run its pending
`finally` clauses (PocketPy generators have no `close()`), and an exception
raised inside a `finally` clause does not record the original as `__context__`.

`0015-with-exit-arguments.patch` calls `__exit__` with the CPython arguments:
`(None, None, None)` on normal exit and `(type(exc), exc, None)` when an
exception leaves the block (PocketPy has no traceback objects). Upstream
called it with no arguments, so a context manager written for CPython,
`def __exit__(self, exc_type, exc, tb)`, raised `TypeError`, and Kipferl's
earlier `0003` exception path passed only the exception. `contextlib.suppress`
now receives the exception type it checks.

### Generator expressions and nested comprehensions

PocketPy 2.2 has no generator expressions, and its comprehensions accept a
single `for` clause with at most one `if`. `0016-generator-expressions.patch`
compiles `(<expr> for ...)`, and a generator expression that is a call's sole
argument (`sum(x for x in xs)`), the way CPython does: into a nested
generator function, `<genexpr>`, called with the iterator of the first
iterable. That iterable is evaluated, and `iter()` applied, in the enclosing
scope, so `(y for y in 5)` raises `TypeError` at once and a class body can use
its own names there; everything else runs lazily in the function's scope, so
its loop variables do not leak. List, set and dict comprehensions with more
than one `for` clause compile to a nested function the same way and return
the built container; single-clause comprehensions keep PocketPy's faster
inline code (and its leaking loop variable). Clauses may carry several `if`
conditions.

The compiler decides by scanning the bracket's tokens for a `for` at its own
level before the first comma. Like other nested functions in PocketPy, the
generator sees the enclosing function's locals as they were when it was
created. `yield` inside a generator expression and `:=` binding in the
enclosing scope are not supported.

### Format specifications

PocketPy 2.2 understood only `[fill][align][width][.precision][f|d|s]`, with a
fill limited to a few punctuation characters, so `'{:,}'`, `f'{n:,.2f}'`,
`'{:x}'`, `'{:+d}'` and `'{:.1%}'` raised `ValueError`, and `f'{-3.5:08.3f}'`
put the zeros before the sign. `0017-format-spec.patch` implements CPython's
format specification mini-language for `int`, `bool`, `float` and `str`:
any fill character, `<`, `>`, `^` and `=` alignment, `+`, `-` and space signs,
`#` alternate forms, `0` padding (grouped like the digits, so
`format(1234, '08,')` is `'0,001,234'`), `,` and `_` grouping (four digits for
`b`, `o`, `x`, `X`), precision, and the `b`, `c`, `d`, `o`, `x`, `X`, `n`,
`e`, `E`, `f`, `F`, `g`, `G` and `%` types. Floats without a type use the
shortest repr, as CPython does. Digits come from the C library's correctly
rounded `printf`. Invalid specifications raise CPython's `ValueError`
messages. The `z` option and locale-aware `n` grouping are not supported.
Float bodies are formatted into a buffer sized from the precision, so any
precision CPython accepts works (`format(1.0, '.201f')`).

A class that defines `__format__` is formatted through it, by f-strings with a
specification, `str.format` and the new `format(value, spec='')` builtin.
Other objects still format their `str()` as a string, a Kipferl leniency where
CPython raises `TypeError`; an f-string field without a specification still
uses `str()` directly. f-strings also accept the `!s` conversion. Only an
f-string field's own text carries its `!conv` and `:` prefix, which the
`OP_FORMAT_STRING` handler splits off; `str.format` and `format()` pass a plain
specification, so `'{:!<5}'.format(1)` and `format(1, ':<5')` use `!` and `:`
as fill characters.

### Errors in except clauses

When evaluating an `except` clause's expression raised, for example
`except (KeyError, Undefined):`, PocketPy jumped back to the same handlers,
which evaluated the clause again forever. `0018-except-clause-errors.patch`
marks a try entry while its clauses are being matched, so a second exception
leaves the statement and propagates like any other error, as in CPython.

### Integer overflow

PocketPy's `int` is a C `int64_t`, and `2**63`, `9223372036854775807 + 1`,
`int('9223372036854775808')` or `math.factorial(21)` silently wrapped to
wrong values. CPython has arbitrary-precision integers. Implementing them
would touch every integer path in the VM, its hashing, the C API that Kipferl's
Rust modules use, and the performance of ordinary arithmetic, so Kipferl keeps
64-bit integers and makes their limit loud: `0019-integer-overflow.patch`
raises the new builtin `OverflowError` (a subclass of the new `ArithmeticError`,
which `ZeroDivisionError` now also derives from) whenever an
integer result does not fit, instead of returning a wrong answer. A program
either gets the CPython result or an exception that names the problem.

Checked are `+`, `-`, `*` (with `__builtin_*_overflow`), `**`, unary `-`,
`abs()`, `//` and `divmod()` for `-2**63 // -1`, `<<` when bits would be lost
(`-1 << 63` still fits), `math.factorial`, `int()` on strings, and integer
literals, which the lexer rejects as too large. `int()`, `round()`,
`math.floor`, `math.ceil` and `math.trunc` raise `OverflowError` for infinities
and out-of-range floats, as CPython does for infinities; NaN still raises
`ValueError`. Parsing now detects overflow from the value rather than the digit
count, so `int('0000000000000000000001')` parses and `-9223372036854775808` is
accepted by `int()`. Floor division and modulo compute magnitudes unsigned, so
`(-sys.maxsize - 1) // 2` is no longer wrong. `bool` arithmetic (`True +
sys.maxsize`) is checked like `int`'s, a `range` whose next step would pass the
64-bit limit ends instead of wrapping, and `int.bit_length()` and `math.gcd()`
work on unsigned magnitudes, so the smallest int no longer hangs or returns a
negative divisor. Integer hashing and bitwise operators keep their wrapping
behaviour, which is correct for them.

`2**63 - 1` and `-2**63` still raise, because `2**63` is computed first; write
`sys.maxsize` and `-sys.maxsize - 1`.

### dict construction and merging

PocketPy's `dict()` accepted only a list or tuple of pairs and no keywords, and
`dict.update()` only another dict, so `dict(zip(keys, values))`,
`dict(a=1)`, `dict(mapping)`, `dict(defaultdict)` and `d.update(key=value)`
raised. `0020-dict-constructor.patch` gives `dict()` and `update()` CPython's
signature: one optional positional argument that is a dict, a mapping (an
object with a `keys` attribute and `__getitem__`) or an iterable of key-value pairs,
plus keyword arguments. It also adds `setdefault()`, `dict.fromkeys()` and
`dict | dict`. Keyword signatures need the compiler, so these methods are
bound once the VM has started rather than while the `dict` type is registered.
Inserting a key calls its `__hash__` and `__eq__`, which may change the source
or overwrite `py_retval()`, so `pk_dict_update_from` and `fromkeys` copy each
key and value into rooted stack slots first and re-index the source entries on
every step. `pk_dict_update_from` has external linkage for `0027`.

Augmented assignment compiled `d |= x` as `d = d | x`, so a dict, list or set
passed to a function was rebound instead of changed. The binary opcodes of an
augmented assignment now carry argument 1, and the VM first calls the
left operand's in-place method (`__ior__`, `__iadd__`, ...) when its type
defines one and falls back to the binary operator when it does not or returns
`NotImplemented`. Immutable builtins skip the lookup. Kipferl's Rust builtins
module defines `list.__iadd__`, `list.__imul__`, `dict.__ior__` and the
in-place set operators.

### Unpacking

PocketPy unpacked only lists and tuples, so `a, b = map(int, line.split())`
or unpacking a generator raised `TypeError`, a starred target had to come
last, and `for` targets could not nest. `0021-unpacking.patch` unpacks any
other iterable. Without a starred target it reads at most one item more than
there are targets, so an endless iterator raises "too many values" instead of
exhausting memory; a starred target collects the rest, as in CPython. The
patch lets the starred target appear anywhere (`first, *middle, last = items`; `OP_UNPACK_EX` now carries the
target counts before and after it), accepts parenthesized targets in `for`
loops and comprehensions (`for i, (key, value) in ...`), and uses CPython's
"too many" and "not enough values to unpack" messages.

### Exception attributes, arguments and causes

PocketPy exceptions had no instance dictionary, so the everyday pattern of a
custom exception storing a field, `self.code = code` in `__init__`, raised
`TypeError: cannot set attribute`; their constructor accepted one argument and
no keywords; and `raise ... from ...` was a syntax error.
`0022-exception-attributes.patch` gives exceptions an instance `__dict__`,
keeps several arguments as the `args` tuple (`ValueError('a', 1)` prints and
reprs as in CPython), lets `__new__` accept keyword arguments so subclasses can
define keyword parameters, and compiles `raise exc from cause`, which sets
`__cause__` and `__suppress_context__`. `BaseException` provides `__cause__`,
`__context__` (always `None`) and `__suppress_context__` defaults. Tracebacks
do not print the cause chain.

### print(file=...) and a default `!=`

`0023-print-file-and-default-ne.patch` adds `print()`'s `file` argument,
which writes the joined text with `file.write()` (and calls `file.flush()` for
`flush=True`, raising `AttributeError` when the object has none). Both are
looked up as attributes, so methods assigned to the instance work too.
`print(message, file=sys.stderr)` and printing into an
`io.StringIO` work; `sep=None` and `end=None` select the defaults as in
CPython. Kipferl's `sys.stdout.write()` flushes C stdio before writing and its
own buffer after, so it and `print()` keep program order when piped.

A class that defined `__eq__` without `__ne__` failed at its definition with
`TypeError: 'C' implements '__eq__' but not '__ne__'`. The patch instead gives
such a class CPython's default `__ne__`: the negation of `type(self).__eq__`,
passing `NotImplemented` through.

### Statement and literal syntax

`0024-syntax.patch` accepts several everyday forms PocketPy rejected:

- `with a() as x, b() as y:` compiles as nested `with` statements, so the
  managers exit in reverse order.
- A bare `*` in a parameter list starts keyword-only parameters, `/` ends the
  positional-only ones, and `*args` may follow parameters with defaults.
  `FuncDecl` records both boundaries (serialized code objects gain the two
  fields, so their minor version is 2), and calls bind as in CPython:
  positional parameters also take keywords (`f(1, b=2)`), keyword-only
  parameters take no positional arguments, positional-only parameters take no
  keywords (they go to `**kwargs` when there is one), and missing, duplicated
  or surplus arguments raise CPython's `TypeError` messages, including a
  keyword passed twice (`f(a=1, **{'a': 2})`). A call with
  keywords or a wrong argument count to an otherwise simple function takes the
  general path. `inspect.signature` reports the parameter kinds and prints the
  `/` and `*` markers.
- Numeric literals and `int()` accept single underscores between digits
  (`1_000_000`, `0x_ff`), and `int()` ignores surrounding whitespace.

### Hashable None

PocketPy set `__hash__ = None` on `NoneType`, `ellipsis` and
`NotImplementedType`, so `{None: 1}`, `set([None])` and grouping by an
optional key raised `TypeError: unhashable type: 'NoneType'`.
`0025-hashable-none.patch` gives the three singletons a constant hash and an
identity `__eq__` (`py_hash` uses the hash of the first type in the MRO that
defines `__eq__`).

### String formatting

`0026-string-formatting.patch` completes the other two formatting styles on
top of `0017`'s mini-language:

- `%`-formatting accepted only bare `%s`, `%d`, `%i`, `%f`, `%r` and `%%`, so
  `'%5.1f'`, `'%-10s'`, `'%05d'` and `'%x'` raised `ValueError`. It now parses
  `%(key)` lookups in any object with `__getitem__` (except a string), the
  `-`, `+`, space, `#` and `0` flags, width and
  precision (including `*`), and every conversion type, and formats each field
  through the mini-language. Fields align right unless `-` is given, as in C.
  Booleans format as the integers 0 and 1 for every numeric conversion and
  `%c`, and a `*` width or precision beyond 32 bits raises `ValueError`. Once a
  `%(key)` field has been used, a positional field (`'%(a)s %s' % {'a': 1}`)
  raises CPython's `TypeError: not enough arguments for format string`.
- `str.format` accepted only positional fields and no keyword arguments. It
  now resolves named fields from keyword arguments, attribute (`{0.name}`) and
  index (`{0[key]}`, whose key may contain braces) accessors, `!r`, `!s` and
  `!a` conversions, and
  replacement fields nested in the specification (`'{:>{width}}'`), with
  CPython's error messages. `str.format_map()` is added.
- `repr()` of a string uses double quotes when the text contains a single
  quote but no double quote, as CPython does, so `repr("it's")` is `"it's"`.

### Unpacking in displays

PocketPy compiled `[*a, *b]`, `(*a,)` and `{*a}` but stored the internal
`star_wrapper` objects as elements instead of the unpacked items, and
`{**a, 'b': 2}` crashed the process with a segmentation fault.
`0027-display-unpacking.patch` expands starred items when list, tuple and set
displays are built (only displays that contain one take the slower path), and
compiles `**mapping` items in dict displays, which `BUILD_DICT` merges with
the same logic as `dict.update()` (`pk_dict_update_from`, declared here).

### Extending a list with itself

`c11_vector__extend` copied from its source after growing the vector, so
`a.extend(a)` and `a += a` read the freed buffer whenever the list had to
grow. `0028-self-extend.patch` rebases a source that lies inside the vector
onto the new buffer. The defect is upstream's (reported in kipferl#71).

### End of input

PocketPy's `input()` returned an empty string at end of input, so a loop that
waits for a particular line, such as `while input() != 'quit':`, spun forever
once stdin closed. It also ended a line at `\r` and left the following `\n` for
the next call, so every line of CRLF input was followed by an empty one.
`0029-input-eof.patch` adds the builtin `EOFError` and raises it, as
`EOF when reading a line`, when input ends before any character of a line; a
final line without a terminator is still returned. `\r\n` is one terminator.
After a `\r`, redirected input is read one byte further and anything but `\n`
is pushed back. A terminal is not read further, because in raw mode Enter sends
a lone `\r`.

### Exception hierarchy

Programs could not derive from a builtin exception other than `Exception`:
`class MyError(ValueError)` was a `TypeError`. `0030-exception-hierarchy.patch` leaves
every builtin exception open for subclassing and gives the hierarchy CPython's
shape. `PermissionError` and `TimeoutError` are `OSError`s, `IndexError` and
`KeyError` are `LookupError`s, `NotImplementedError` and `RecursionError` are
`RuntimeError`s and `UnboundLocalError` is a `NameError`. The types with fixed
indices keep them; `pk_complete_exceptions` rebases them after creation and
adds the missing classes, including the warning categories. A failed import
raises `ModuleNotFoundError` and sets its `name`. The `OSError` children that
map to `errno` values are created by the runtime.

### Trace functions that raise

A signal handler cannot run Python code itself. The runtime installs a trace
function from the handler, and that function runs the Python handler at the next
line. `0031-trace-raise.patch` lets the trace function raise, so `KeyboardInterrupt`
and exceptions from signal handlers reach the running program.


## 0032-lazy-modules

Defer optional C stdlib modules (`vmath`, `array2d`, `inspect`, `os`, `io`,
`math`, `dis`, `random`, `json`, `gc`, `time`, `easing`, `traceback`, `enum`,
`pickle`, `base64`, `importlib`, `unicodedata`, `conio`, `lz4`, `cute_png`,
`msgpack`, `periphery`, `pkpy`, `picoterm`) out of `VM__ctor` so they load on
first import instead of every process launch. Reserve `tp_vec2..tp_chunked_array2d`
slots so subsequent exception type indices stay unchanged, export `py_newpackage`
and `py_load_builtin_module` for the Rust lazy module finder without recursing
through `py_import`, and propagate exceptions raised inside `callbacks.lazyimport`.


## 0033-precompiled-bytecode

Support build-time precompiled bytecode for embedded modules and v2 apps:
serialize and deserialize `tp_bytes` constants in `CodeObject` (bumping
`CODEOBJECT_VER_MINOR` to 3), scan attached `SourceData` lines on demand in
`SourceData__get_line` so tracebacks from bytecode keep exact source lines,
export `py_compile_to_bytecode`, `py_free_bytecode`, and `py_execo_with_source`,
and add a process-wide `py_set_precompiled_exec` hook consulted by `py_exec`
before compiling `EXEC_MODE` sources (including `kPythonLibs_builtins` inside
`VM__ctor`).

## Kipferl compiler

`0034-kipferl-compiler.patch` removes PocketPy's lexer and single-pass compiler and includes
Kipferl's own from `pocketpy/kipferl/` (see `pocketpy/kipferl/README.md`). The
new compiler parses the whole program, resolves every name, and then writes
bytecode. This adds `nonlocal`, default values that are expressions, evaluated
annotations and `from __future__ import annotations`, f-strings with `{x=}`,
nested format fields and implicit joining, every `match` pattern, `type`
statements, scoped comprehensions, and `match`, `case` and `type` as names.

The patch also changes the VM for the new instructions: closures share cells,
functions keep their defaults and annotations per function object, class bodies
run in their own frame, calls accept several `*` and `**` arguments, and
generators support `send`, `throw`, `close` and `yield from`. `exec` and `eval`
inside a function see a snapshot of its local variables, like CPython.

The bytecode format is now version 1.4. Older bytecode is rejected.
Functions may have up to 4096 local variables (`PK_MAX_CO_VARNAMES`).

A build with `-DK_GC_STRESS=1` collects garbage after every allocation and
overwrites freed objects, so AddressSanitizer runs find values without a root.

## Attribute order

`0035-attribute-order.patch` moves the attribute dictionary of instances, types and modules to
`pocketpy/kipferl/namedict.c`. It keeps attributes in insertion order, so
`vars(obj)`, `obj.__dict__` and everything printed from them no longer changes
from run to run. Up to eight attributes need no hash index, which also makes
small objects smaller.

## 0036-fast-startup

Speed up VM startup, C binding registration, and bytecode deserialization:
- Add a direct C signature parser fast path in `py_newfunction()` for simple
  binding signatures (`name(a, b=None, *args, **kwargs) -> T`), falling back to
  `pk_compile()` for anything else.
- Shrink `pk_string_table.table` from 65,536 slots (512 KiB) to 4,096 slots
  (32 KiB) to reduce startup page faults.
- Pre-reserve vectors and skip building the compile-only `names_inv` map during
  `CodeObject__deserialize()`.

## 0037-startup-alloc-reduction

Cut startup heap allocator churn across glibc, musl, and macOS:
- Allocate `NameBucket` entries in `py_namev()` from 16 KiB bump slabs freed
  in `pk_names_finalize()` instead of one `PK_MALLOC()` per interned name.
- Avoid allocating a throwaway root `CodeBlock` or reserving empty vectors
  during `CodeObject__deserialize()` and `FuncDecl__deserialize()`, and avoid
  `c11_strdup("")` for empty `qualname` strings.

## 0038-compact-codeobject-names

Deduplicate `py_Name` strings per serialized `CodeObject` tree (bumping
`CODEOBJECT_VER_MINOR` to 5) so each identifier is stored and interned once
per module instead of once per reference across nested functions, and
pre-reserve `FuncDecl.kw_to_index` during deserialization.

### List sorting

`0039-list-sort.patch` moves `list.sort()` to `pocketpy/kipferl/sort.c`.
`reverse=True` reversed the sorted list, which also reversed equal items. The
new code sorts the reversed list and reverses the result, like CPython, so
equal items keep their order. `Counter.most_common` depends on it. The key
function runs once per item, and a list that changes during its own sort raises
`ValueError` instead of leaving the sort with freed memory.

### Built-ins and special methods

`0040-builtin-protocols.patch` gives built-ins the errors of CPython when a type lacks the
method they need. `len(1)`, `abs("a")`, `round("a")`, `divmod("a", 1)`,
`-"a"` and `~1.5` raised `AttributeError` and now raise `TypeError`.

It also checks what such a method returns. `py_bool()` returned the length
itself, so a `__len__` that gave -1 looked like an error without an exception
and crashed the runtime, and a length of `2**32` was false. A class that
defined `__hash__` without `__eq__` got the hash of `object`. `reversed()` is
an iterator now, uses `__reversed__` or `__len__` with `__getitem__`, and
rejects sets and generators. `abs`, `round` and `-` accept a `bool`.

### Wrong results without an error

`0041-silent-wrong-results.patch` fixes operations that gave a wrong result and no error:

- `long is short` compared a pointer with text and could be true for two
  different strings.
- `a != b` ignored an `__eq__` that was added after the class was created, such
  as the one of a dataclass. `object.__eq__` now returns `NotImplemented` for
  different objects, so the other operand gets its turn.
- `&`, `|`, `^`, `<<`, `>>` and `@` never tried the reflected method. Its name
  is looked up only after the left operand has declined.
- `dict.pop(key)` returned `None` for a missing key instead of raising
  `KeyError`.
- `True == 1` was false, so `{1: "a", True: "b"}` kept two keys. A `bool` now
  compares, hashes and passes `isinstance(value, int)` like the number.
  `~True` is -2. `py_issubclass()` still keeps both types apart, because the
  runtime stores them differently.
- `hash(1.0)` differed from `hash(1)`, and an object that equals a string and
  has its hash did not find it in a dict.
- `Table(a=1) == Table(a=1)` was false for a subclass of `dict`.
- `set.intersection(iterator)` and `difference` tested each item against an
  iterator that the first test used up. The set operators now decline operands
  that are not sets, as in CPython.

### Text and numbers

`0042-number-text.patch` lets `int(text, base=16)` and `round(x, ndigits=1)` take their last
argument by name. `int()` accepts every base from 2 to 36, the base 0 and both
cases of a prefix. The text of a float follows CPython from 1e15 to 1e17 and
for the smallest numbers: `1e15` is `1000000000000000.0`, and `5e-324` is no
longer `4.94065645841247e-324`.

### Musl allocator hook and compressed precompiled stdlib bytecode

`0043-musl-allocator-and-lz4-bytecode.patch` adds four startup and size
improvements without changing `pocketpy.h`:

- `py_set_allocator(malloc_fn, realloc_fn, free_fn)` lets non-sanitizer Linux
  musl runtimes install a faster allocator (such as `mimalloc`) before
  `py_initialize()`. Under ASan, TSan, MSan, glibc, macOS, or Windows,
  `PK_MALLOC`/`PK_REALLOC`/`PK_FREE` remain direct `malloc`/`realloc`/`free`
  and `py_set_allocator` is a no-op.
- `VM__ctor` reserves the `tp_stdc_Memory..tp_stdc_Bool` type slots as `NULL`
  instead of constructing the unimportable `stdc` module and its types on
  every launch.
- `CodeObject__loads_ex(..., verify_checksum, ...)` skips the per-load 32-bit
  checksum scan for trusted read-only stdlib bytecode already verified at
  build time and stored in `.rodata`.
- `py_execo_trusted_lz4` decompresses LZ4-block-compressed build-time stdlib
  bytecode in ~50 lines of bounds-checked C11 before deserializing it.

### Builtins exit/quit and reserved type guards

`0044-builtins-exit-and-null-type-guards.patch` fixes two engine boundaries:

- `builtins.exit` and `builtins.quit` now raise `SystemExit(code)` (with `None`
  when called with no argument, accepting any object like CPython) instead of
  calling C `exit()`, so `finally` blocks, `with` blocks, `except SystemExit`,
  `atexit` handlers, stream flushes, and temporary asset cleanup always run.
- `pkl__read_type` and `pkl__read_raw_value` reject reserved or unloaded type
  slots (`ti == NULL`), closing raw-type forging through crafted pickles
  against disabled `stdc` slots or unimported optional C modules.

### Containers that contain themselves, limits of both stacks, and frozenset

`0045-containers-and-stack-limits.patch` stops several crashes and wrong texts.

- A list, dict, tuple or set that contains itself prints as `[...]`, `{...}`, `(...)` or `set(...)`
  at that place. A bit in the object header marks a container while it is printed.
- `py_call` and every Python call check how much of the C stack and of the value stack is left, and
  raise `RecursionError`. Deeply nested containers used to overflow the C stack. Functions with many
  local variables used to write past the end of the value stack below the recursion limit, so it now
  holds 262144 values instead of 16384. The memory is only used when it is needed.
- Two functions are new in the public API: `py_checkstack`, for native functions that call
  themselves, and `py_hasdict`, which tells whether an object has a `__dict__`.
- `repr(bytes)` escapes every byte that is not printable ASCII. It used to copy bytes that looked
  like UTF-8. `repr(str)` writes `\x08` instead of `\b`.
- A range prints and compares by its numbers and can be a dict key.
- Built-in types and functions report the `__module__` `builtins`. Every value has `__class__`.
  Assigning `__class__` raises `TypeError`, because each reference carries the type.
  `repr` of a class names its module.
- `frozenset` exists and shares its methods with `set`. `set(0)` and `set(None)` raise `TypeError`,
  and the repr of a subclass of `set` names it.
- The next threshold of the garbage collector is computed without a division by zero and without
  converting a number to `int` that does not fit.

The code is in `kipferl/stack.c`, `kipferl/range.c` and `kipferl/object.c`.

### Positions, widths and searches in text

`0046-text-positions.patch` counts characters where PocketPy counted bytes. Strings are stored as UTF-8, so
`"aüb".find("b")` gave 3 instead of 2, and every script that cut text at the result cut at the wrong
place. The code is in `kipferl/text.c`.

- `find`, `index`, `count`, `startswith` and `endswith` take `start` and `end` with CPython's rules.
  `startswith` and `endswith` take a tuple. `rfind` and `rindex` are new.
- `ljust`, `rjust` and `center` pad to a width in characters, with any fill character.
- `strip()` takes `None` and removes every kind of white space.
- Text with a NUL character is searched and compared as a whole. `"\0" in "abc"` was true.
- Indexes, slice bounds and counts of any size work for str, bytes, list and tuple. They were cut to
  32 bits, so `text[:sys.maxsize]` lost the last character and `[1][2**32]` was 1. A `bool` and an
  object with `__index__` are accepted. The error texts follow CPython.
- `slice()` takes one to three arguments.
- `bytes()` takes a count, bytes, a bytearray, any iterable, an object with `__bytes__`, and text with
  an encoding. `b"a" in data` looks for a part instead of a number.
- `str(data, encoding)` decodes. `encode` and `decode` moved to the Rust runtime, which knows more
  encodings and error handlers. Text that is not valid UTF-8 no longer ends the program.

### Default values in signatures of C functions

`0047-bytes-default.patch` lets the fast signature parser read the default `b''`. The signatures of `bytes()` and
`bytearray()` went through the whole compiler at each start.

### A limit for nested C calls

`0048-nested-call-limit.patch` counts C calls that call each other for nested values, and stops them with
`RecursionError` at CPython's limit of 10000. Before, only the free C stack was a limit. A release
build needs so little of it that `repr` of 50000 nested tuples used 4 GB of memory.

- `repr`, `str`, formatting, comparisons, `isinstance` and `pickle.dumps` count like CPython 3.12.
  They stop at the same depth and with the same text. CPython's limit does not depend on
  `sys.setrecursionlimit()`. Nested hashes are not counted, as in CPython, but the C stack still
  limits them.
- `py_enterrecursion` and `py_leaverecursion` replace `py_checkstack` in the public API. They count
  C calls, Python calls, or both.
- The repr of a container writes to one buffer for all levels. Each level used to make a string of
  its own, so memory grew with the square of the depth.
- `pickle.dumps` of a list that contains itself ended the program. It raises `RecursionError` now.
  CPython can pickle such a list.
- Lists and tuples have `<`, `<=`, `>` and `>=`. Tuples had only `<`, and lists had none.
- `isinstance` and `issubclass` accept nested tuples of classes, and `issubclass` accepts tuples.
- The basic methods of `set` are native. `finally: names.discard(name)` failed at the recursion
  limit, so `repr` of an `OrderedDict` could be cut off after a `RecursionError`.
- Comparing two lists no longer reads freed memory when a comparison changes one of them.
- A long chain of `**` is a `SyntaxError`, like other expressions that are nested too deeply. It
  overflowed the C stack.

The code is in `kipferl/stack.c`, `kipferl/object.c` and `kipferl/parser.c`.

### Collections for big values

`0049-collect-big-values.patch` lets the garbage collector look at the size of the garbage too. It used to count new
objects only, and to run only when a function was called.

- Big objects, and the items of lists and dicts, count with their size. A collection starts when they
  need twice as much as after the last one, and at least 32 MB more. `text += "a"` 60000 times used
  2 GB of memory and uses 70 MB now. Small objects are still limited by their number.
- The end of each round of a loop is a place for a collection too. `while` and `for` loops without a
  call never freed anything.
- `py_addmemory` is new in the public API. A native object reports memory of its own with it.
  `bytearray` does.

### Annotations of a class

`0050-class-annotations.patch` lets a program set `__annotations__` of a class and keeps the
dictionary that reading it creates. `TypedDict` uses this to give a class the
keys of all its bases.

### `ascii()` and results that are not text

`0051-ascii-builtin.patch` adds `ascii()`. `"%a" % value`, `"{!a}".format(value)` and
`f"{value!a}"` share its code. `py_str` and `py_repr` now refuse a
`__str__` or `__repr__` result that is not text. Before, callers read the
memory of a list or a number as text.

### Suspended generators, slices, ranges and real types in `match`

`0052-suspended-generators.patch` closes several gaps:

- A generator that stops inside a `try` or `with` block registers itself in the
  VM. A collection that finds it unreachable keeps it, and `close()` runs its
  blocks right after. `py_closegenerators()` does the same for the rest at the
  end of the program, after the `atexit` functions. An error goes to
  `sys.stderr`, as in CPython. CPython closes a generator as soon as nobody
  refers to it, here it happens at the next collection.
- `OP_FOR_ITER` checks for garbage, so that rounds a comprehension filters out
  count too. `OP_JUMP_FORWARD` no longer does.
- `f(*items, option=value)` unpacks `items` after the keywords.
- `match` recognises sequences and mappings by their real type and by
  `collections.abc`, not by the name of the class.
- `StopIteration.value` and `yield from` use the first argument.
- `list[slice] = value` and `del list[slice]` with any step.
- `range` has a length, items, slices, `index()`, `count()`, `start`, `stop`,
  `step` and a constant time `in`.
- `vars()`, and dict methods for `__dict__`. `locals()` at the top of a module
  is `globals()`.
- `py_pushtmp()` clears its slot. A collection followed what an earlier value
  had left there.

### No crash from calls, class numbers and names

`0053-calls-names-and-limits.patch` removes ways in which a program could end the process:

- A callable that is not a function never receives `self` in the slot for the receiver. It becomes the
  first argument (`k_resolve_callable`, `k_call_type` in `vm.c`). A class stored as a class method called
  itself without end. `__init__` may assign to its `self`, and must return `None`.
- A program that creates more classes than there are numbers gets a `RuntimeError`. The modules of the
  runtime have a reserve.
- The table of names grows, and the `str` objects of names are found by the number of the name. The old
  tables ended the process at 65,000 keyword names. A call with many keywords no longer compares each
  name with all others; the compiler and `**` refuse duplicates already.
- `dict.popitem()` looks for the number of the entry, because a key can be unequal to itself.
- A text of more than 2 GiB is a `ValueError`. A repetition that gets no memory is a `MemoryError`.
- `types.MethodType(function, object)` works.

### An attribute of an object hides the method of its class

`0054-instance-attribute-over-method.patch` lets `value.method()` look at the names of the object before those of its class, as
`getattr(value, "method")()` did already. A property of the class still wins. Calls of class methods and
of functions in modules skip a search that never found anything.

### Numbers, rounding and sequences as in CPython

`0055-numbers-and-sequences.patch` moves the operators of `int`, `float` and `bool` to `kipferl/number.c`:

- `repr()` of a float finds the shortest text also next to a power of two. PocketPy printed
  `5.9604644775390625e-08` for `2**-24`, and CPython `5.960464477539063e-08`.
- An `int` and a `float` are compared exactly, and `int / int` is rounded once. PocketPy converted
  ints above 2**53 to a float first. `math.trunc()`, `floor()` and `ceil()` return an int unchanged.
- `bool` works in every operator. `0.0 ** -1` and a power that is too large raise an error. A negative
  number with a fractional power raises `ValueError`, because there are no complex powers.
- `int()` and `float()` read what CPython reads: space of all scripts, single underscores between
  digits, digits of all scripts, `bytes`. They refuse hex floats, an empty text and `nan(1)`. They ask
  `__int__`, `__float__` and `__index__`.
- `round()` and `sum()` are native. `round()` takes the even digit in the middle. `sum()` adds up the
  rounding errors, as CPython does since 3.12.
- The format option `z` drops the sign of a zero.
- Tuples can be joined and repeated. `list.index()` accepts an end.
- An object that only has `__getitem__` can be iterated. `range()` accepts `__index__` objects. A module
  can define `__getattr__`. `map()` takes several iterables, and `filter(None, ...)` works.

## 0056: the math module

`0056-math.patch` replaces the `math` module of PocketPy and the Rust part of it by `pocketpy/kipferl/math.c`.

- Every function gives the results and the errors of CPython 3.12 for zeros, infinities, NaN, very
  large and very small numbers, and objects with `__float__` or `__index__`. `sqrt(-1)`, `acos(2)`
  and `fmod(1, 0)` returned NaN, `exp(1000)` returned infinity.
- `isclose()` has the relative and absolute tolerance of CPython. `fsum()` adds exactly.
- New: `cbrt()`, `comb()`, `dist()`, `erf()`, `erfc()`, `exp2()`, `isqrt()`, `lcm()`, `lgamma()`, `nextafter()`,
  `perm()`, `prod()`, `remainder()`, `sumprod()`, `ulp()`, and `hypot()`, `gcd()` with any number of
  arguments.
- The basic functions, for example `exp()` and `sin()`, are those of the C library, as in CPython.
  Release builds for Linux use musl. There the last digit differs from glibc in about 4 % of the
  results. `acosh()` of musl gives a number for some values below 1, so the domain is checked first.
- Results that do not fit into 64 bits raise `OverflowError`.

## 0057: union types

`int | str` returned `int`, so `isinstance("a", int | str)` was false without an error, and
`None | int` raised `TypeError`. `0057-union-types.patch` and `pocketpy/kipferl/union.c` add a union type.

- `int | None` is an object of `types.UnionType` with `__args__`, a repr, `==` in any order and a hash.
  `isinstance()` and `issubclass()` accept it, also inside a tuple.
- `Union[...]` and `Optional[...]` of the `typing` module give unions too. They print as in CPython.
- `int | 5` raises `TypeError`.
- A built-in type can have a name with a module, such as `types.UnionType`. `__name__` and `__module__`
  are the two parts of it, as in CPython.
- Not covered: `list[int]` still is `list`, so its arguments are lost.
- The Python part of `typing` is compiled when Kipferl is built, not at each `import typing`.

## 0058: super() and property

`super()` in a class method gave the parent class itself, so `super().create()` ran with the parent as
`cls`. `0058-super-and-property.patch`, `pocketpy/kipferl/super.c` and `pocketpy/kipferl/property.c` correct this.

- `super()` always is an object that remembers the class or object it was called for. Class methods,
  `__new__` and `__init_subclass__` of the parents get that class. `super(Class, cls)` works too.
- `super().__init_subclass__()` ends at `object`, which accepts no keywords.
- `property` has `getter()`, `deleter()`, `fdel`, `__doc__` and four arguments, also by name. The
  decorators make a new property. `@Base.name.setter` in a subclass changed the property of `Base`.
- A missing getter, setter or deleter is an `AttributeError`, and so is setting an attribute of an
  object without a `__dict__`.
- `dict.fromkeys()` is a class method, so a subclass of `dict` makes its own objects.
- `Class[key]` calls `__class_getitem__()`.

## 0059: dict views

`dict.keys()`, `values()` and `items()` returned iterators. They were empty after the first loop and
could not be compared. `0059-dict-views.patch` and `pocketpy/kipferl/view.c` make them views.

- A view reads the dict each time, so it shows later changes. `len()`, `in`, `reversed()` and `repr()`
  work on it.
- `keys()` and `items()` have the operators and comparisons of sets, with any iterable on the other
  side. Only results are hashed, so `items()` may contain lists.
- A dict that changes its size in a loop raises "dictionary changed size during iteration".
- `len()` of a dict iterator is a `TypeError`.

## 0060: arguments of native functions, and tracebacks

`0060-native-arguments.patch` lets more native functions take their arguments by name, and shows handled errors in full.

- `str`, `round`, `compile` and `__import__` take keyword arguments. `k_native_keywords` in
  `pocketpy/kipferl/object.c` has the table of names.
- `hex()`, `bin()` and `chr()` accept a bool or an object with `__index__()`. `ord()` accepts a `bytes`
  or `bytearray` of length 1.
- Inside `except X as error:`, `traceback.format_exc()` returned None. `k_handled_exception` finds the
  exception that the frame or one of its callers handles. `sys.exc_info()` uses it too.
- `traceback.format_exception()` is new, and `traceback.print_exc()` has the argument `file`.
- A traceback ends with the notes of `add_note()`.

## 0061: methods, type() and pickling by name

`0061-methods-and-types.patch` and three new files in `pocketpy/kipferl/` complete the objects that stand for functions and
classes.

- `method.c`: bound methods compare and hash by their object and function, so they can be members of a
  set. `first.press == second.press` is false even if the objects are equal. A `staticmethod` object can
  be called. `iter(function, stop)` is new. Built-in functions know their name.
- `type.c`: the default `repr()` names the module, as in `<__main__.Shop object at 0x...>`. The names of
  a class can be assigned. A class can name another `__module__`.
- `type(name, bases, names, **keywords)` makes a class. It shares `k_create_class` in `vm.c` with the
  class statement.
- `pickle.c`: functions, methods and nested classes are stored as the names that lead to them. A native
  function was stored as its address, which failed in the next process. Modules cannot be pickled.
- `obj.__dict__` of a built-in object is an `AttributeError` instead of None. A method has the attributes
  of its function.

## 0062: error texts and small syntax

`0062-error-texts.patch` makes texts and two rules of the syntax follow CPython.

- `total += None` names the operator `+=` in its error.
- `type([].append)` and `type(print)` are `builtin_function_or_method`. `k_type_of` in
  `pocketpy/kipferl/method.c` decides what a program sees.
- A string with wrong escapes gives one warning, with the complete path of the script.
- `match name := value:` is accepted. `{name := 1: 2}` is a `SyntaxError`.

## 0063: type numbers without a sign

`0063-wide-type-numbers.patch` changes `py_Type` from `int16_t` to `uint16_t`, so a program can create about 64,000 classes
instead of 31,700. No code used a negative type number. A method bound to a type stores that number in an
`int`, where the sign marks `__new__`. The size of `py_TValue` stays 24 bytes.

## 0064: the folders that imports search

`0064-import-path.patch` stops imports from the current folder. `pocketpy/kipferl/import.c` looks for source files:
the folders in `sys.path`, or in the `__path__` of the parent package. Built-in modules still come before all of them
and need no file system call.

- A script gets its own folder as `sys.path[0]`, and `-c` gets `''`, as in CPython.
- In a packed program (`kipferl build` and `kipferl run`), the packed modules stand for its own folder. A folder that the
  program puts before its own one wins over them, and they win over every later folder. They come last if the program
  removed its own folder from the list. A package from another folder has no packed parts.
- A packed program does not search its own folder. A module that is not packed is missing, unless the program adds its
  folder to `sys.path`. The current folder, also as `''`, is there only if the program adds it.
- Only regular files are modules. A pipe or a folder named `name.py` is skipped.
- The unused loader for shared libraries is gone.

Different from CPython: built-in modules win over a file next to the script, and a folder without `__init__.py` is not
a package.

## 0065: names of a scope

`0065-names-of-a-scope.patch` moves `dir()` from Python to C (`builtins_dir` in `pocketpy/kipferl/object.c`), where it can
see the scope of its caller.

- `dir()` lists the names that `locals()` has. `dir(value)` calls `__dir__`, sorts the names of a module and works for
  built-in objects again.
- `globals()`, `vars()` and `locals()` at the top of a module, and `module.__dict__`, are one object. Each module keeps
  it, and the garbage collector marks it.

## 0066: the module in the name of an uncaught exception

`0066-exception-module.patch` writes `configparser.NoSectionError` instead of `NoSectionError` at the end of a traceback, as
CPython does. Built-in exceptions and those of the program itself have no module. The names in `repr(type)` did not change.

## 0067: escape what cannot be printed

`0067-printable-text.patch` lets `repr()` escape every character that CPython 3.12 escapes, for example `\x85`, `\u200b` and
lone surrogates. `pocketpy/kipferl/printable.h` holds the ranges of Unicode 15.0 in 1,500 bytes and is written by
`scripts/generate_unicode_tables.py`. `str.isprintable()` uses the same table. A test compares all characters with CPython.

## 0068: format specifications of other objects

`0068-object-format.patch` raises `TypeError` for `f"{None:>8}"` and every other object without its own `__format__()`. The
engine formatted `str(value)` before. `complex` has its own `__format__()`.

## 0069: which operand of an operator is asked first

`0069-right-operand.patch` follows CPython for `a + b` with two types:

- A subclass on the right with its own reflected method is asked first. For a comparison it need not have its own one.
- `bytes`, `bytearray`, `str`, `list` and `tuple` ask `__radd__` and `__rmul__` of the other object before they fail.
- Arithmetic with two operands of one type asks only the left one.
- A class without `__ne__` uses the one of `object`, which asks `__eq__`. Creating a class adds no method to it any more.
- A negative number with a fractional exponent gives a complex number.
- A class of a program that is called `bytearray` is no longer taken for the built-in one. `int()` of such an object
  crashed before.

## 0070: cause and context of an exception

`0070-exception-chain.patch` moves the text of a traceback and the module `traceback` to `pocketpy/kipferl/traceback.c`.

- `BaseException` holds `context`, `cause` and `suppress_context`. Raising an exception records the one that is being
  handled. The garbage collector marks both.
- The frames of an exception are a vector without objects. The first program that reads `__traceback__` moves them into an
  object that traceback, frame and code objects share. None of them keeps the variables of a function alive.
- A traceback keeps up to 4,096 different frames. Equal frames that follow each other are counted, and the text shows three
  of them and the number of the others.
- Functions of `<builtins>` are written in Python but have no frame, because they are native in CPython.

Different from CPython: a frame object has only `f_lineno` and `f_code`, a code object only `co_filename` and `co_name`,
and `tb_next` cannot be set. The markers under the source line are missing. The marker of a `SyntaxError` ends with its line.

## 0071: arguments that a call does not have

`0071-argument-count.patch` fixes a memory safety bug. `{}.get()` and `getattr(x)` read an argument from behind the arguments of the call,
where the stack holds what an earlier call left there. A script could end with a segmentation fault. `slice.__eq__()` and the
unused `array2d.get()` did the same. They count their arguments first now, with CPython's texts.

- Test builds define `K_CHECK_ARGUMENTS`. `k_call_checked` in `pocketpy/kipferl/stack.c` then puts values behind the
  arguments that no function can use, and the process ends with "a C function read behind its arguments". Release builds do
  not have this check.
- `crates/kipferl-runtime/tests/missing_arguments.rs` calls every native function with fewer arguments than it needs.

## 0072: complex is a class

`0072-complex-class.patch` replaces the class `complex` of `python/builtins.py` with one in C, in `pocketpy/kipferl/complex.c`.

- A complex number holds both floats in the value itself, so it needs no memory of its own.
- `isinstance(value, complex)` and subclass tests see a real class. Operators, `complex()` from text, `repr()`, `hash()`
  and the error texts follow `Objects/complexobject.c`.
- `(-8) ** 0.5` and literals such as `2j` no longer look up the name `complex`.
- `cmath.isclose` takes its options by name.
- Modules in Rust use `pk_newcomplex` and `pk_castcomplex`.

## 0073: built-in functions as class attributes

`0073-unbound-builtins.patch` stops a class from turning a built-in function into a method. `length = len` in a class body, `Tools.length = len`
and `setattr(Tools, "length", len)` keep a plain function, as in CPython. `pocketpy/kipferl/method.c` stores it as a
`staticmethod`.

CPython decides this by the language of a function: functions in C never bind. Some functions are in the other language here,
so two lists in `method.c` name them. A new library function that is not in the language of CPython belongs in a list.

Different from CPython: `Tools.__dict__["length"]` is the `staticmethod` object.

## 0074: fields of errors and positions of syntax errors

`0074-error-fields.patch` adds `pocketpy/kipferl/errors.c`.

- `SyntaxError` and its children have `msg`, `filename`, `lineno`, `offset`, `text`, `end_lineno`, `end_offset` and
  `print_file_and_line`. The second argument fills them, and `str()` adds the file and the line.
- The lexer, the parser, the symbol table and the code generator pass source positions to every error. `K_AT(node)` is the
  text of a node, `K_SPAN(first, last)` a range, and `K_LINE(line)` a line without a column.
- `UnicodeDecodeError`, `UnicodeEncodeError` and `UnicodeTranslateError` keep all their arguments in `args`.
- `AttributeError` has `name` and `obj`, `NameError` has `name`. The engine fills them when a lookup fails.
- `args` stays complete when the `__init__` of a subclass does not call `super().__init__()`.
- Errors of a wrong call name the class: `Shop.__init__() missing 1 required positional argument: 'name'`.
- The fields are in a tuple that an exception makes when it needs it. The garbage collector marks it.

Different from CPython: the `args` of errors about scopes, such as a duplicate parameter, also hold the position. A few
messages for uncommon mistakes differ, and with them their position.

## 0075: super with one argument, id and `__debug__`

`0075-small-gaps.patch` closes small gaps:

- `super(Class)` makes an object without an instance. As a class attribute it binds to the instance that reads it.
- `id()` of a number, a boolean, `None` or a built-in function is a number. It depends on the type and the content, and it is
  odd, so that no other object has it. It was None.
- `exit()` and `quit()` take `code` by name.
- `locals()` lists `*args` after the keyword-only parameters.
- `__debug__` is the constant True. Nothing can bind or delete it. With `compile(optimize=1)` it is False and `assert` is
  left out, and `optimize=2` also leaves out docstrings.
- `from math import nothing` is an `ImportError` that names the module and its file. It was a `ModuleNotFoundError`.

Different from CPython: some errors about `__debug__` end at a different column.

## 0076: types of modules that were not imported

`0076-types-of-unimported-modules.patch` fixes crashes of the modules that only PocketPy has. Modules load at their first import, so a type of `vmath`
or `array2d` does not exist before that.

- `array2d` loads `vmath`, because the positions in a grid are `vec2i` values. The reader of the C pickle loads the module
  of each value that it makes.
- `!=` of vectors and matrices passes on an error of the comparison. It returned the pending exception as its result.
- `vec2i // 0` and `vec2i % 0` are a `ZeroDivisionError`. They stopped the process.
- `k_new_complex()` writes all bytes of the value, so that a pickle of it is always the same.

## 0077: iterators that end, and the methods of enum classes

`0077-iterators-that-end.patch` corrects results that were wrong without an error:

- The iterator of a list started again when the list had grown after the end, and the one of a dict or set raised a
  `RuntimeError`. The end is final now.
- `reversed(list)` is a `list_reverseiterator` that reads the list at every step. It copied the list at the start.
  `list.__reversed__()` exists.
- The module `enum` puts `__iter__`, `__len__` and others on `type`, because the engine has no metaclasses. Only enum
  classes show them now. After `import enum`, `hasattr(int, "__iter__")` was True and `reversed({1: 2})` failed.
- `reversed()` of a `MappingProxyType` gives its keys.
- `"%d x %d" % point` takes the values of a named tuple.

Different from CPython: `reversed(dict)` reads the keys once, at the start. An iterator of a set that changed says
"dictionary changed size during iteration".

## 0078: no cmath in the engine

`0078-no-cmath.patch` removes the Python source of `cmath`. `crates/kipferl-runtime/src/modules/cmath.rs` replaces it.

## 0079: precision of integers in `%`

`0079-integer-precision.patch` uses the precision of `%d`, `%x`, `%X` and `%o` as the least number of digits: `'%.3d' % 7` is `007`. It
was ignored without an error. The precision of `%c` has no effect.

## 0080: the recursion limit counts like CPython

`0080-recursion-limit.patch` allows as many calls as `sys.getrecursionlimit()` says. The error came one call too early.

## 0081: attribute hooks and descriptors

`0081-attribute-hooks.patch` adds `pocketpy/kipferl/attribute.c`.

- A class can define `__getattribute__`, `__setattr__` and `__delattr__`. They were ignored without an error.
- An attribute of a class can be a descriptor, an object with `__get__`, `__set__` or `__delete__`. A special method can
  be one too.
- `py_TypeInfo` has two new fields. `methods` keeps the hooks of a class, and the garbage collector marks them.
  `descriptor` says which of the three methods the instances have. Both change when a class or one of its bases
  changes, so an ordinary attribute costs one comparison at most.
- An error in `__set_name__` gets a note that names the attribute and the class.
- `del page.title`, where only the class has `title`, says that the object has no such attribute.

`py_tpfindmagic` is inline in optimised builds only. In a debug build one more variable per level used up the C stack
just before 10,000 nested dicts. The margin there is about 100 KB, so watch the frames of `k_binaryop_counted` and
`k_call_checked`.

Different from CPython: `reversed(x)` does not take a descriptor object as `__reversed__`.

## 0082: `with` finds both methods first

`0082-with-finds-both.patch` looks up `__enter__` and `__exit__` before it runs the block. A block ran even if the class had no
`__exit__`, and the error came after it.

## 0083: the names of a class are read-only

`0083-read-only-class-names.patch` refuses every change through `Class.__dict__`. The object is a `mappingproxy` in CPython. `setattr()` still
changes the class.

## 0084: `setattr()` and `delattr()` return None

`0084-setattr-gives-none.patch` drops the result of `__setattr__`, `__delattr__` and the setter or deleter of a property. The two functions
returned it.

## 0085: no C pickle and no ComputeThread

`0085-no-c-pickle.patch` removes the C code of `pickle` and the type `ComputeThread`. `crates/kipferl-runtime/src/modules/pickle.rs`
has the module `pickle`. `header/0085-no-c-pickle.patch` removes `py_pickle_dumps` and `py_pickle_loads` from
`pocketpy.h`, and `pocketpy/kipferl/pickle.c` is gone.

## 0086: text with a NUL, and the identity of a NaN

`0086-nul-and-nan.patch` fixes comparisons that gave a wrong result without an error.

- `"a\0b" in ["a\0c"]` was true, because the engine compared short strings up to the first NUL. It compares the size and
  every character now. The same mistake was in format specs, keyword names, error texts, docstrings and tracebacks.
- A module with a NUL was cut there and ran without the rest. It raises `SyntaxError` now, as do `compile()`, `eval()`
  and `exec()`.
- Two NaNs were one key in a dict and one item in a set. Every new NaN now gets a number, which copies of the value
  keep in `extra` of `py_TValue`. So `x in [x]` is true for a NaN `x`, and another NaN is another key.
- `float(x)` gives `x` itself if it is a float.
- `==` on two integers, floats or strings no longer goes through a method call, and lists use it for their items.

Different from CPython: a NaN from `array.array` or `json.loads` is a new or the same object in other cases.

## 0087: special methods go through their descriptor

`0087-bound-special-methods.patch` binds every special method in the way that CPython does: find it in the type, then call `__get__`.

- `__bool__` as a property, `__set_name__` as a classmethod, `__index__` as a staticmethod and similar forms work.
  The engine ignored them, or called them with the wrong arguments.
- `py_tpfindmagic` gives a method object for everything that is not a plain function. The common case costs the same.
- `@classmethod` over a property, a staticmethod or another descriptor gives what the inner one returns. It gave a bound
  method, which is always true.
- `__new__`, `__init_subclass__`, `__class_getitem__`, `__reversed__` and `__length_hint__` follow the same rule, and
  `yield from` finds `send` as an ordinary attribute.
- The hidden function `_kipferl_special(value, name)` does this lookup for library code in Python.

## 0088: marks that a program cannot set, and the order of isinstance()

`0088-held-types.patch` adds `pocketpy/kipferl/held.c`.

- A class of the library can stand for a tuple, an int or a string, for example a named tuple. The type says so in its
  new field `held`, which only `_kipferl_holds(cls, kind)` sets. The attribute `_kipferl_base` is gone, and an object
  with an attribute `_kipferl_native` is no longer taken for a tuple of types.
- `isinstance(value, (A, B))` asks each class in turn: first the type of the value, then its `__class__`. It read
  `__class__` once, and earlier than CPython does.
- `set`, `deque` and `array` keep their items in `_kipferl_items`, so a subclass can have its own `_a`, `_items` or
  `_values`.
- The bytecode version is 7, because cached library code uses the old attribute.

## 0089: what an import statement takes from sys.modules

`0089-sys-modules.patch` moves the import functions to `pocketpy/kipferl/import.c` and lets `sys.modules` decide, as in CPython.

- `pk_import` is an `import` statement: it takes what the program put in `sys.modules`, of any type. A removed module
  loads again, and `None` raises ModuleNotFoundError.
- `py_import` is for native code. It uses the module list of the engine and always gives a real module. While a
  built-in module loads, its own imports do the same. So an odd value in `sys.modules` cannot reach code that does not
  expect it.
- The engine keeps the first `sys.modules` dict. If the program sets another object as `sys.modules`, imports still use
  the first one.
- A built-in module cannot load twice. After its removal, an import gives the same object again, and
  `importlib.reload` raises ImportError.
- `from x import a` and `from x import *` work with any object, also with one that is no module.

## 0090: modules that a program makes

`0090-module-objects.patch` gives the type `module` a `__new__` and an `__init__`, both in `pocketpy/kipferl/import.c`.

- The engine does not list such a module. Its data are its own, so it can have the name of a loaded module, and the
  garbage collector frees it like any object.
- `module` can be a base class. An instance has the data of a module, but the engine treats it as an ordinary object:
  `importlib.reload` refuses it.
- The global names of a frame come from a dict or from an object with a `__dict__`. Only modules were allowed, and
  `exec(code, obj.__dict__)` crashed for other objects. The names of a class are an error, as in CPython.
- Functions and classes that `exec()` makes in the names of a module have the name of this module in `__module__`.

## 0092: the assigned name of a function in call errors

`0092-assigned-function-names.patch` names a function by its `__qualname__` in the error for a wrong call, also when
the program assigned it. `functools.wraps` and `dataclass` do that, so a wrong call of a decorated function said
`deco.<locals>.wrapper()` and not the name of the function. The name comes from `k_function_qualname()` in
`pocketpy/kipferl/vm.c`.
