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
| `generator.c` | Generators: `send`, `throw`, `close`, `yield from`. |
| `function.c` | Function attributes and the cell type. |
| `object.c` | `__qualname__`, `__doc__` and `super()` for types. Errors and result checks of `len()`, `bool()`, `abs()` and `divmod()`. Reflected operators and named arguments of native functions. |
| `stack.c` | How deep C calls are nested, how much of both stacks is left, and the repr of containers. |
| `range.c` | The text, comparison and hash of a `range`. |
| `text.c` | Positions, widths and searches in text, indexes and slice bounds of every sequence, and `bytes()`. |
| `namedict.c` | The attributes of instances, types and modules, in insertion order. |
| `sort.c` | `list.sort()`. |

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
