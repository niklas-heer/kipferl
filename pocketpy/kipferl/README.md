# Kipferl's Python front end

`pocketpy/vendor/pocketpy.c` includes the C files in this directory. They
replace PocketPy's lexer and compiler and add the runtime parts the language
needs. PocketPy compiled a program in one pass while reading it. That design
could not support `nonlocal`, scoped comprehensions or defaults that are
expressions, because it had to emit code before it knew how a name is used.

A program passes through four steps:

| File | Step |
| --- | --- |
| `lexer.c`, `literals.c` | Split the source into tokens. Decode numbers, strings, bytes and f-strings. |
| `ast.c`, `parser.c` | Build the syntax tree in an arena that is freed after compilation. |
| `symtable.c` | Decide for each name whether it is local, global, a cell or free. |
| `codegen.c` | Write PocketPy bytecode. |

`compiler.c` runs the steps and reports syntax errors. The other files run
the result:

| File | Content |
| --- | --- |
| `vm.c` | Cells, class creation, calls with unpacked arguments, f-string and `match` instructions. |
| `generator.c` | Generators: `send`, `throw`, `close`, `yield from`. Closing generators that nobody finishes. |
| `function.c` | Function attributes and the cell type. |
| `object.c` | `__qualname__`, `__doc__` and `super()` for types. Errors and result checks of `len()`, `bool()`, `abs()` and `divmod()`. Reflected operators and named arguments of native functions. |
| `stack.c` | How deep C calls are nested, how much of both stacks is left, and the repr of containers. |
| `range.c` | The text, comparison, hash, length, items and slices of a `range`. |
| `text.c` | Positions, widths and searches in text, indexes and slice bounds of every sequence, and `bytes()`. |
| `number.c` | The operators of `int`, `float` and `bool`, rounding, `sum()`, and numbers from and to text. |
| `attribute.c` | `__getattribute__`, `__setattr__`, `__delattr__` and descriptors. |
| `namedict.c` | The attributes of instances, types and modules, in insertion order. |
| `sort.c` | `list.sort()`. |
| `list.c` | Assigning and deleting slices of a list. Joining, repeating and searching lists and tuples. `reversed(list)`, and `__length_hint__` of the iterators. |
| `names.c` | The dict methods of `__dict__`, `vars()` and `globals()`. |
| `super.c` | `super()` in methods and class methods, and `super(Class, object)`. |
| `type.c` | The names of types, and the default `repr()`. |
| `held.c` | Named tuples and members of `IntEnum`, which hold a tuple or number because no class can derive from these types yet. |
| `method.c` | Bound methods, `staticmethod`, `classmethod` and `iter(function, stop)`. |
| `property.c` | The type `property`. |
| `view.c` | The views that `dict.keys()`, `values()` and `items()` return. |
| `union.c` | The type of `int \| str`, `Union[...]` and `Optional[...]`, and the names of types. |
| `import.c` | Where imports look for source files: `sys.path` or the `__path__` of the package. The packed modules have the place of the program's own folder. Also what `sys.modules` decides: an `import` statement takes what the program put there, and loads a removed module again. Also the type `module`, whose objects a program can make. |
| `traceback.c` | The frames, cause and context of an exception, traceback objects, the text of an uncaught error and the module `traceback`. |
| `math.c` | The `math` module. Special values, errors, `gamma()`, `fsum()`, `hypot()` and `sumprod()` follow CPython's own C code. |

## Rules

- These files are first-party code. Edit them directly. They are not part of the
  patch series, but `pocketpy.c` does not compile without them, so change both in
  one commit when they depend on each other.
- The compiler creates Python objects for constants. The garbage collector runs
  only at call instructions, never during compilation. Code that can call back
  into Python must keep its values on the VM stack.
- Errors leave the compiler through `k_error`, which jumps out and frees the
  arena. Keep no other allocation alive across a call that can fail.
- A change to the instructions or to `CodeObject` needs a new
  `CODEOBJECT_VER_MINOR` in `pocketpy.c`.
- CPython 3.12 defines the behaviour. Tests are in `conformance/cases/language/`.

## Base classes

A PocketPy class has one base class. `k_choose_base` in `vm.c` decides before
the class body runs what happens to further bases. `kipferl check` warns about
the same classes, so change both together.

These bases may stand next to another one:

- `typing.Generic` and `typing.Protocol`, also with a subscript and in any
  position. They only inform type checkers. The class derives from the first
  base that is not one of them.
- `object`, or any class that the chosen base derives from already, such as
  `class C(A, ABC)` when `A` is an `ABC`.
- Several `TypedDict` classes. The new class gets the annotations of all of
  them.

Every other combination is `TypeError: Kipferl does not support classes with
several bases yet ('C' has 'A' and 'B')`. This includes empty mixins, because
`isinstance` would give a wrong answer. A base that is listed twice or before
one of its own subclasses gives the error of CPython.

`metaclass=type` is allowed. Every other metaclass is `TypeError: Kipferl does
not support metaclasses yet ('C' uses 'M')`. Other keywords go to
`__init_subclass__`.
