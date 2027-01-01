# Changelog

All notable user-facing changes are documented here.

## [0.11.1] - 2027-01-01

This is a maintenance release. Programs behave the same as with 0.11.0.

### Security

- The website's dependencies use js-yaml 4.3.3, which fixes GHSA-2xrw-5p2q-h55j.
  Crafted YAML could take too much CPU time or memory. The `kipferl` binary does
  not contain this library.

## [0.11.0] - 2026-12-31

This release repairs what new users meet first: `kipferl check`, the terminal
output, the documentation and the website. The examples of the README and of the
first documentation pages now run in our tests.

### Highlights

- **`kipferl check` gets to the point.** It shows the differences from Python that
  your source proves and names the questions that only your data can answer. `--all`
  lists every open difference with its places and its condition.
- **`tui.box(..., border="rounded")` works.** The README showed it, but it raised
  a `TypeError`. A test now compares Kipferl's own modules with their
  documentation.
- **Boxes, tables and prompts are correct** with emoji, accents, wide characters
  and narrow terminals, and `tui.table` shows numbers.
- **kipferl.dev is new.** The homepage shows your first build, what works and how
  fast apps start. The documentation has everything that made the README long.

### Changed

- **Breaking: an unknown border or colour name raises `ValueError`.** It was
  ignored. `ansi.fg` and `ansi.bg` also refuse colour numbers outside 0 to 255.
- **Breaking: the keywords of `tui.box` and `tui.rule` set what their names say.**
  In `tui.box`, `border_color` set the border and `padding` the colour. In
  `tui.rule`, `color` set the character, and a text in `align` the colour.
- **Breaking: `width` of `tui.progress` is a number.** A text such as `"20"` was
  ignored and now raises `TypeError`.
- **Breaking: `tui.box` has no `border_style` any more.** It never set the border.
  Use `border="rounded"` and `border_color="cyan"`.
- **Breaking: `tui.table` refuses a row that is not a list, a tuple or `None`.** It
  left the row out.
- **Breaking: `term.cursor_up()` and the other moves refuse a text or a `float`.**
  They moved by 1.
- **Breaking: `sys.stdin` and `input()` keep the `\r` of lines that end with
  `\r\n`.** Use `line.rstrip()` for text that comes from Windows.
- **Breaking: small differences in built-ins are gone.** `SystemExit` from
  `sys.exit()` without a value has no `args[0]`, so use `code`. `os.environ`
  refuses names that are not text, also in `get()`, `pop()` and `in`.
  `__abstractmethods__` is a `frozenset`, so it has no `[0]`.
- **Breaking: a wrong default of `input.select` or `input.multiselect` raises an
  error.** A text was ignored, and a wrong index started at the nearest choice.
- `tui`, `input`, `ansi`, `term` and `args` take their arguments by the names in
  the documentation.
- `tui.rule` puts its title where `align` says: left, middle or right. It was always
  in the middle.
- `tui.progress` shows your own text for `elapsed`, such as `"2s"`.
- `input.prompt` accepts any value as `default` and returns its text.
- `tui.table` cuts cells with "…" when the terminal is too narrow to wrap them.
- `input.select` and `input.multiselect` replace the list with one line that shows
  the answer. A default can be a text or an index.
- `kipferl check` explains each difference in a plain sentence. It no longer names
  basics such as `if` and `return` as untested.
- `kipferl check --strict` no longer fails because of a difference that your source
  leaves open.
- `kipferl check` reads the arguments of a call. It now reports
  `int("ffffffffffffffff", 16)`, `struct.unpack(">Q", b"\xff" * 8)` and
  `re.IGNORECASE.name`, which fail in Kipferl.
- `kipferl check` names each place of a difference, also in other files.
- `kipferl check --json` has a new number, `summary.rare`: the differences that your
  source leaves open. They also count in `summary.different`. Each finding has the
  new fields `condition` and `rare`.
- `kipferl deps catalog` shows the results of this machine first, and each result
  once. `--json` still has all records.

### Fixed

- `tui.table` shows numbers and other values. Those cells were empty.
- `tui.rule()` without a title draws a line. It printed an empty line.
- Boxes, tables, rules and progress lines stay straight with emoji, accents, wide
  characters, tabs and several lines, and fit into a narrow terminal.
- `tui.progress` stays between 0% and 100%.
- `tui`, `term` and `input` keep their order with `print()` when the output goes to
  a pipe or a file.
- `input.prompt` and `input.password` accept letters such as "ü" and up to 64 KiB
  of text. Arrow keys no longer cancel them.
- `term.read_key()` returns one key at a time and knows more arrow, Home and End
  keys. Arrow keys work over a slow connection, also in the prompts.
- `tui`, `term` and `input` raise `OSError` when their output cannot be written, for
  example on a full disk. Only a closed pipe stays quiet.
- `str.format()` reports broken fields like CPython. `"{0:{1}".format(1, 2)` says
  "unmatched '{' in format spec".
- `datetime.strftime()` calls `dst()` of your tzinfo class for every format, and asks
  for the offset and the name in the order of the format.
- Errors for a wrong call name the function that you wrote, also with
  `functools.wraps`. They named the wrapper.
- `kipferl check` shows the line of a syntax error. It reports
  `int(x.hexdigest(), 16)` if `x` comes from a function such as `hashlib.sha256()`,
  because the number is too large for Kipferl.
- `kipferl check` names a missing module even if the program handles that itself.
- `kipferl release` breaks its lines between words in a narrow terminal.
- Generators have `__name__` and `__qualname__`, and `repr()` shows the full name.
- `kipferl build` names a missing asset and the setting to correct. Other file
  errors name the file too.
- Kipferl commands end quietly when the reader closes the pipe, as in
  `kipferl deps catalog | head`.

## [0.10.0] - 2026-12-31

Kipferl now follows CPython 3.12 much more closely, and tests check this with
every change. Some scripts that relied on the old behaviour need small edits.
The breaking changes below name them.

### Highlights

- **Much more of Python works**, and [a public list](conformance/STATUS.md)
  shows what matches CPython, what differs and what nobody has tested yet.
- **Apps start faster.** On Linux they start four to nine times as fast as with
  0.9.7, on a Mac 1.6 to 5 times as fast.
- **`kipferl check`** names what in your program Kipferl does not support, with
  file and line. It does not run the program.
- **`kipferl release`** builds your app for macOS and Linux, with checksums, an
  install script and a Homebrew formula.
- **Security fixes** for key presses, imports, `pickle` and memory. Rebuild your
  apps to give them these fixes.

### Security

- **Breaking: apps never read key presses from an inherited file descriptor.**
  An app that was started with descriptor 3 open took its content as the
  answers to menus and questions. Anything that starts your app could answer
  for the user by accident.
- **Breaking: apps and scripts never import from the folder you start them in.**
  An app that tried to import a module that was not packed ran a file of that
  name from the current folder. Apps now use their packed modules, and the
  folders that the program adds to `sys.path`.
- **Breaking: `pickle` and `copy` ask an object what to keep.** They ignored
  `__getstate__`, `__setstate__` and `__reduce_ex__`, so a password that a class
  leaves out was still in the pickle.
- `{}.get()` without a key and `getattr()` with one argument raise `TypeError`.
  They read memory behind their arguments, which could crash the program.
- `tarfile` has the extraction filters of CPython 3.12. Pass `filter="data"`
  for every archive that you did not make yourself. As in CPython 3.12,
  extraction without a filter trusts the archive, which can then write outside
  the target folder. The only sign is a `DeprecationWarning`, and Python hides
  it when the call is in an imported module.

### Changed

#### Modules and built-ins

- **Breaking: `sqlite3` keeps changes only after `commit()`.** `close()` or the
  end of the program discards the rest. Add `commit()`, use `with connection:`,
  or pass `isolation_level=None` for the old behaviour. Errors are
  `sqlite3.Error` classes instead of `RuntimeError`.
- **Breaking: `json.load()` and `json.dump()` take an open file.** A file
  name does not work any more.
- **Breaking: `csv.reader` and the functions of `itertools` return iterators.**
  They returned lists. Use `list(...)` where you need a list. `reversed()` returns
  an iterator too.
- **Breaking: exceptions have CPython's hierarchy.** `PermissionError` is an
  `OSError` and `KeyError` is a `LookupError`, so an `except` clause may catch
  more than before. `struct.error`, `gzip.BadGzipFile` and `zipfile.BadZipFile`
  are no longer a `ValueError`. `binascii.Error`, `copy.Error` and
  `signal.ItimerError` are classes of their own, so they do not catch other
  errors any more. A failed import raises `ModuleNotFoundError`,
  which is still an `ImportError`.
- **Breaking: positions in text count characters.** `find()`, `index()`,
  `count()`, `ljust()` and `rjust()` counted bytes, so text with letters such
  as "ä" gave other numbers. Remove any correction that you added for this.
- **Breaking: `pickle` uses CPython's format.** Kipferl and CPython can read each
  other's pickles of the standard data types. There are limits. Integers over 64
  bits raise an error. Types such as `list[int]` lose their parameters, and
  `re.I` and `signal.SIGINT` arrive as plain integers. `pickle.loads()` refuses
  data that Kipferl 0.9 or older wrote, and the error says so. Load the data with
  that version and save it as JSON, or create it again.
- **Breaking: `re` matches like CPython.** It has lookaround, backreferences
  and atomic groups. Bad patterns raise `re.error`.
- **Breaking: small differences in built-ins are gone.** `dict.pop(key)` raises
  `KeyError` for a missing key. `True == 1` is true. `set(None)` raises
  `TypeError`. `|`, `&`, `-` and `^` of sets accept only sets. `copy.deepcopy()`
  copies objects and sets. `math.sqrt(-1)` raises `ValueError` instead of
  returning NaN. A comprehension does not leave its variable behind.
  Changing a class through its `__dict__` raises `TypeError`.
- **Breaking: `xml.etree.ElementTree.tostring()` returns bytes.** Pass
  `encoding="unicode"` for text. `ElementTree.write()` writes bytes too.
- **Breaking: `xml.etree.ElementTree` puts the namespace into names.** The tag
  of `<a xmlns="urn:one"/>` is `{urn:one}a`. It was `a`, with no sign that
  the namespace was gone. Malformed XML raises `ParseError`, a `SyntaxError`
  with `code` and `position`. It was a `ValueError`.
- **Breaking: `tomllib` and `toml` return dates and times as objects.** They
  returned text before. `tomllib.load()` needs a file opened with `"rb"`.
- **Breaking: `configparser` ignores the case of option names.** It also fills
  in `%(name)s`. Write `%%` for a percent sign, or pass `interpolation=None`.
- **Breaking: `random.seed()` gives the numbers of CPython 3.12.** Seeded
  programs give other numbers than before.
- **Breaking: a class cannot extend `bytearray`.** `class B(bytearray)` raises
  `TypeError`, as for `bytes`. It was accepted, but `B()` gave a plain
  `bytearray` without your methods.
- **Breaking: the smaller modules follow CPython too.** Look here if a script
  behaves differently: `argparse`, `array`, `base64`, `binascii`, `collections`,
  `dataclasses`, `datetime`, `functools`, `glob`, `hmac`, `http.client`, `io`,
  `logging`, `os`, `pathlib`, `shutil`, `statistics`, `struct`, `subprocess`,
  `tempfile`, `textwrap`, `time`, `urllib.parse`, `uuid` and `yaml`.

#### Files and imports

- **Breaking: `__file__` in a built app is an absolute path.** It is in the
  folder of the executable, or in the folder with the unpacked assets. Without
  assets it was a relative name, so programs that used it looked in the current
  folder. `sys.path[0]` is the folder of the script or the executable. `sys.path`
  was empty.
- **Breaking: a folder that your program puts before its own one wins over
  packed modules.** After `sys.path.insert(0, "plugins")`, `import config` takes
  `plugins/config.py`. A packed `config.py` won before.

#### Commands

- `kipferl build` accepts a missing module if the program handles it, for
  example with `try` and `except ImportError`. If the import is inside a
  function, the build gives a warning instead of an error.
- After a build, Kipferl names up to five things in the program that it does
  not support. `kipferl check` shows all of them.
- `kipferl build` and `kipferl release` show each `SyntaxWarning` of your own
  files, for example for the escape in `"\d"`. The finished app does not show it
  again.
- `kipferl build`, `kipferl release` and `kipferl check` name each `__del__`
  method of your own classes, because Kipferl never calls it. `kipferl check`
  also names `__slots__`, which has no effect.

### Added

#### Commands and documents

- `kipferl check` reads a program and names what in it Kipferl does not
  support, with file, line and a suggestion where there is one. It runs
  nothing. `--json` gives the result to editors, CI and coding agents.
- `kipferl release` builds an app for macOS and Linux and writes everything
  needed to share it: an archive for each platform, SHA-256 checksums, an
  install script, a Homebrew formula and a text for the release page. With
  `--github --confirm v1.0.0` it also creates the GitHub release with your own
  `gh` login. It never replaces an existing release.
- `kipferl.json` accepts `name`, `version`, `description`, `homepage`,
  `license` and `repository`. `kipferl release` uses them.
- [Tests against CPython 3.12](conformance/STATUS.md) for the modules and
  built-ins that Kipferl offers. They run in CI, and the public list of
  supported features and known differences is generated from their results.
- kipferl.dev has a [changelog](https://www.kipferl.dev/changelog) with an Atom
  feed.

#### Language and built-ins

- Python syntax: `nonlocal`, `yield from`, every `match` pattern, `type`
  statements, f-strings with `{x=}` and nested fields, default values that are
  expressions, evaluated annotations, and several `*` and `**` arguments in one
  call. Generators have `send()`, `throw()` and `close()`.
- `frozenset`, `ascii()`, `oct()`, `iter(function, stop)`, `str.translate()`,
  exception notes, and the missing methods of numbers, text, `bytes`,
  `bytearray` and `tuple`. Programs can derive from every built-in exception.
- Tracebacks show the exceptions that led to an error, name the function of
  every frame and the module of the exception. `__traceback__`, `__context__`
  and `sys.exc_info()` work, and `traceback` has `print_exception()` and
  `format_tb()`.
- Errors carry their details: `SyntaxError` has `lineno`, `offset` and `text`,
  `AttributeError` has `name` and `obj`, and Unicode errors have `start` and
  `end`.
- `sys.version_info`, `os.stat()`, `time.gmtime()` and similar records are
  tuples, and `isinstance()` knows the abstract classes of `collections.abc`
  that built-in types belong to.
- `complex` is a class, so `isinstance(x, (int, float, complex))` works. It
  raised `TypeError` if `x` was, for example, text.
- `int | str` works in `isinstance()`, and `typing.get_args()` and
  `typing.get_type_hints()` return what you wrote.

#### Modules

- New modules: `abc`, `collections.abc`, `copyreg`, `difflib`, `keyword`, `linecache`,
  `reprlib`, `shlex`, `string`, `types`, `unicodedata`, `warnings` and
  `zoneinfo`. The larger runtime also has `calendar`, `fileinput`, `getopt`,
  `grp`, `optparse`, `pprint` and `pwd`.
- `sqlite3` has `rollback()`, `with connection:`, `executemany()`,
  `executescript()`, named parameters, `sqlite3.Row` and shared databases in
  memory.
- `zipfile`, `tarfile` and `gzip` write archives, and `shutil.make_archive()`
  makes ZIP and tar files.
- `xml.etree.ElementTree` can search and change documents: `find()`,
  `findall()` and `findtext()` with paths and namespaces, `iter()`, `get()`,
  `set()`, `remove()`, slices, `indent()`, `iterparse()`, `register_namespace()`
  and parsers with your own target.
- `logging` has handlers, formatters, the logger tree and the place of the call.
  `csv` has dialects and `csv.Sniffer`. `dataclasses` has `field()`, `order`,
  `replace()` and `asdict()`. `enum` has `IntEnum`, `StrEnum`, `Flag` and
  `IntFlag`.
- `itertools` and `statistics` have every function of CPython 3.12.
- `inspect.signature()` shows annotations and follows wrapped functions,
  `isinstance()` works with `@runtime_checkable` protocols, and
  `TypedDict("Name", {...})` works. `unittest` assertions say which values
  failed.
- Library functions take arguments that they refused before. Examples are
  `uuid.UUID(bytes=...)`, `heapq.nlargest(..., key=...)`, `key` in `bisect`,
  `random.sample(..., counts=...)`, `hashlib.md5(..., usedforsecurity=False)`
  and `tomllib.loads(..., parse_float=...)`.
  `base64.b64decode(..., validate=True)` refuses every foreign character.
- `contextlib.redirect_stderr()`.

### Performance

- On Linux, built apps start four to nine times as fast as with 0.9.7. On our test
  machine, hello world starts in 1.6 ms instead of 12 ms, an app with `argparse`
  and `json` in 3.1 ms instead of 12 ms, and one with `sqlite3` in 2.0 ms instead
  of 18 ms. The gain is smaller on a Mac, 1.6 to 5 times as fast: macOS itself
  needs a few milliseconds for each start. A check in CI fails if startup
  becomes much slower again.
- Apps are larger, because more of Python works. Hello world has 2.8 MB on Linux
  instead of 1.9 MB. An app that needs the larger runtime has about 5.6 MB, a
  little less than before.

### Fixed

#### Language and built-ins

- Classes can control their attributes. `__setattr__`, `__delattr__`,
  `__getattribute__` and descriptors were ignored without a message, so a class
  that checks its values this way ran without its checks.
- Endless recursion, deeply nested data, a container that contains itself and
  functions with many variables raise an error or work. They could end the
  program with a crash.
- Loops free memory while they run. Building a text of 60,000 characters one by
  one used 2 GB and now uses 70 MB.
- An uncaught exception prints only its traceback, and error texts match those
  of CPython in many more places.
- A `with` statement raises `TypeError` before its block runs if the object has
  no `__exit__`. `"%.3d" % 5` gives `005`, and `"ß".capitalize()` gives `Ss`.
- `super()` in a class method passes on the right class. `Child.create()` could
  make an object of the parent.
- `dict.keys()`, `values()` and `items()` can be read more than once and show
  later changes.
- `list.sort(reverse=True)` keeps the order of equal items, and `vars(obj)`
  keeps the order of assignment.
- Text with a NUL character is compared as a whole. `"a\0b" in ["a\0c"]` was
  true. Source code with a NUL raises `SyntaxError`. It was cut there before.
- Two different NaNs are two keys of a dict.
- Special methods can be properties, class methods, static methods or other
  descriptors.
- `super(Class)`, `exit(code=3)` and `__debug__` work.
- `dir()` without an argument lists the names of the current scope.
- `BlockingIOError` has `characters_written`, and `dict.get.__name__` is `get`
  after you give the method another name.

#### Modules

- `contextlib.contextmanager` passes exceptions to the generator, so its
  `except` and `finally` blocks run.
- `gzip`, `tarfile` and `zipfile` report damaged data instead of returning a
  part of it.
- `toml` and `tomllib` keep the order of keys, and `toml` and `yaml` keep `inf`
  and `nan`.
- `typing.NamedTuple("Point", [...])` works, and the class form has `_make()`,
  `index()` and comparisons. The function form always raised an error.
- A subclass of `date`, `time`, `timedelta` or `ZoneInfo` can have attributes
  such as `_day`. They changed the date itself before.
- `copy.deepcopy()` and `pickle` raise `RuntimeError` if a dict changes while they
  read it.
- Attributes with names such as `_items` in your own subclass of `deque` or `set`
  no longer break the object.
- `pickle` refuses `os.environ`, code objects and other objects that Python
  refuses. It can write methods such as `dict.fromkeys`.
- A subclass of `random.Random` with its own `random()` or `getrandbits()` changes
  all methods that depend on it.
- `heapq.nlargest()` and `heapq.nsmallest()` accept more than 256 items.
- A built-in function that a class keeps stays a function. So
  `logging.Formatter.converter = time.gmtime` works, the usual way to log in
  UTC.
- `self.converter(...)` works in a `logging` formatter of your own.
- `cmath` gives the results of CPython. `cmath.log10(-1)`, for example, was
  wrong, and `cmath.sqrt(4)` returned a float.
- `operator` follows CPython. `operator.abs()` calls `__abs__`, `countOf()` and
  `indexOf()` accept every iterable, `concat()` accepts tuples, and
  `length_hint()` works for sets, dicts, bytes and ranges.
- `operator.length_hint()` knows the length of iterators of lists, tuples, text,
  bytes, ranges and dicts.
- `slice.indices()` exists, and `collections.deque.index()` accepts a start and a
  stop. `io.BytesIO` and `tempfile.SpooledTemporaryFile` have `readinto1()`.
- `types.ModuleType("name")` makes an empty module, so you can put a stand-in into
  `sys.modules`.
- `signal.Handlers(0)` gives `signal.SIG_DFL`.
- `os.link()` links a symbolic link itself. It followed the link before.

#### Commands and imports

- Commands no longer take an option as the value of the option before it.
  `kipferl build app.py -o --yes` used to write a file named `--yes`.
- Imports follow `sys.modules`. A program can replace a module, remove it to load
  it again, or block it with `None`. This was ignored without a message. A
  built-in module cannot load twice, so you get the same one back.
- A file named `json` without an ending no longer breaks `import json`.
- `sys.argv[0]` is the name of the script as you typed it, also with
  `kipferl run` and `kipferl dev`.
- `kipferl dev` starts a script exactly like `kipferl run`. `sys.path[0]` is the
  folder of the script.
- `kipferl run -- -- FILE` passes the second `--` on to your program. Only the
  first one belongs to Kipferl.
- `kipferl add` accepts packages that need Python 3.12. It counted as 3.11.

## [0.9.7] - 2026-12-28

### Security

- The website's dependencies use postcss-selector-parser 7.1.8, which fixes
  GHSA-67xj-gfww-g738. A crafted CSS selector could take quadratic time to
  parse. The CLI, runtime, and loader are unchanged from 0.9.6.

## [0.9.6] - 2026-12-20

### Changed

- kipferl.dev now runs on Cloudflare Workers instead of Vercel. Pages, docs,
  and links stay at the same addresses. The CLI, runtime, and loader are
  unchanged from 0.9.5.

## [0.9.5] - 2026-12-16

### Added

- The website homepage has a walkthrough that shows how a short script becomes
  a standalone command. It simulates the output in the browser and runs no
  Python. The CLI, runtime, and loader are unchanged from 0.9.4.

## [0.9.4] - 2026-12-16

### Security

- The CLI and full runtime use serde_json 1.0.157, which fixes
  RUSTSEC-2026-0649, RUSTSEC-2026-0650, and RUSTSEC-2026-0659. Kipferl does not
  use the affected serde_json features.

## [0.9.3] - 2026-12-06

### Changed

- The Nix flake builds against a newer nixpkgs-unstable snapshot (2026-12-01).
  The CLI, runtime, and loader are otherwise unchanged from 0.9.2.

## [0.9.2] - 2026-12-06

### Security

- The full runtime bundles a newer SQLite for the `sqlite3` module (rusqlite
  0.41.1 with libsqlite3-sys 0.39.1), which fixes known vulnerabilities in the
  previous copy. Rebuild standalone applications to include it.

## [0.9.1] - 2026-12-05

These fixes apply to applications built with a CLI whose embedded runtime and
loader include them. Applications built earlier keep the old behaviour until
they are rebuilt.

### Added

- `kipferl build --yes` (`-y`) downloads missing target components without
  asking.
- Installation instructions for Arch Linux and Omarchy (x86_64) through the
  signed `[nheer]` pacman repository.

### Fixed

- `input()` raises `EOFError` when its input ends instead of returning an empty
  string forever, and reads `\r\n` as one line ending. A script that relied on
  `''` at end of input needs `except EOFError`.
- `kipferl build` no longer treats closed or redirected input as consent to
  download target components. It asks only on a terminal and otherwise stops,
  naming `--yes`.
- `kipferl build` refuses an output path that names the input script, a bundled
  module or an asset, including through a symbolic or hard link. `-o app.py`
  used to replace the source with the built artifact.

### Security

- Release builds of the CLI no longer package unverified runtime or loader files
  found in `crates/kipferl-cli/assets` below the current directory (or in the
  checkout they were compiled from) when cross-building. Components come from
  `KIPFERL_RUNTIME_DIR`, the verified download cache or a checksummed download.
- Standalone applications key their cache on a SHA-256 of the complete runtime
  and program. Two applications of equal size that shared their first kilobyte
  used to share a cache directory and could run each other's code when started
  at the same time.
- Standalone applications and `kipferl run` cache executables in
  `$XDG_CACHE_HOME/kipferl` or `~/.cache/kipferl` instead of the temporary
  directory, with a per-user temporary directory when the home directory cannot
  be written. A cache directory owned by another user, for example one left by
  `sudo`, is never used: a new private directory in the temporary directory
  replaces it for that run. `KIPFERL_CACHE_DIR` still selects another location.

## [0.9.0] - 2026-11-12

Scripts can use much more everyday Python syntax and formatting. An integer that
does not fit in 64 bits now raises an error, which can break a script.

### Highlights

- **More syntax**: `try` with `else` and `finally`, generator expressions, and
  unpacking such as `first, *rest = items`.
- **Formatting of numbers and text** with `f'{n:,}'`, `'%05d'` and
  `'{name}'.format(name=x)`.
- **Integer overflow raises `OverflowError`.** It returned wrong numbers before,
  without a message.
- **`with` closes files** when `return`, `break` or `continue` leaves the block.
- **Two crashes are gone**: merging dicts with `{**a, **b}` and
  `items.extend(items)`.

### Added

- `try` statements accept `else` and `finally` clauses. `finally` runs on
  normal completion, on exceptions, and when `break`, `continue` or `return`
  leaves the block; a `return`, `break` or `continue` inside `finally`
  replaces a pending return as in CPython. Each way out of a `try` statement
  compiles its `finally` clause again, so nesting `try`/`finally` inside
  `finally` clauses more than ten levels deep raises `SyntaxError`.
- Generator expressions, lazily evaluated as in CPython: `sum(x * x for x in xs)`,
  `any(...)`, `"".join(...)` and `next((x for x in xs if ...), None)`.
  Comprehensions accept several `for` and `if` clauses
  (`[(a, b) for a in xs for b in ys if a != b]`).
- The format specification mini-language for numbers and strings, except the
  `z` option:
  thousands separators (`f'{n:,}'`, `'{:_}'`, `f'{price:,.2f}'`), `b`/`o`/`x`/`X`
  with `#` prefixes, `e`/`g`/`%` types, `+` and space signs, `=` alignment and
  any fill character and any precision. Zero padding now follows the sign
  (`f'{-3.5:08.3f}'` is `-003.500`). New `format()` builtin, `__format__` support and the `!s`
  conversion in f-strings.
- `%`-formatting supports flags, width, precision, `%(key)s` mappings and every
  conversion type (`'%5.1f'`, `'%-10s'`, `'%05d'`, `'%x'`), and `str.format`
  supports named, attribute and index fields, conversions and nested
  specifications (`'{name}'.format(name=x)`, `'{:>{w}}'`); `str.format_map()`
  is new.
- `dict()` and `dict.update()` accept mappings, any iterable of pairs and keyword
  arguments (`dict(zip(keys, values))`, `dict(a=1)`, `dict(defaultdict)`), and
  dicts gain `setdefault()`, `dict.fromkeys()` and the `|` and `|=` operators.
- Augmented assignment calls `__iadd__`, `__ior__` and the other in-place
  methods first, as in CPython: `items += more`, `items *= n`, `d |= other`
  and `s |= other` change a list, dict or set in place (and `*=` an
  `array.array`), so a function that receives it changes the caller's object.
- `typing.Optional`, `Union`, `Literal` and the other special forms can be
  subscripted outside annotations (`MaybeInt = Optional[int]`), and `typing`
  provides `NamedTuple`, `TypedDict` and `NewType`.
- Any iterable can be unpacked (`a, b = map(int, line.split())`), the starred
  target may appear anywhere (`first, *middle, last = items`), and `for`
  targets nest (`for i, (key, value) in enumerate(pairs)`).
- `raise NewError(...) from err` sets `__cause__`, and exceptions accept several
  arguments (`ValueError('a', 1).args`).
- `print()` accepts `file=` (`print(message, file=sys.stderr)`), and `sep` and
  `end` accept `None`.
- `with a() as x, b() as y:`, keyword-only (`*`) and positional-only (`/`)
  parameters, `*args` after parameters with defaults, and digit separators in
  literals and `int()` (`1_000_000`, `int('1_000')`, `int(' 42 ')`). Arguments
  bind as in CPython: positional parameters accept keywords (`f(1, b=2)`),
  keyword-only parameters reject positional arguments, a missing one raises
  `TypeError` at the call, and positional-only parameters reject keywords.
  `inspect.signature()` shows the `/` and `*` markers.
- `ArithmeticError`, the base class of `OverflowError` and `ZeroDivisionError`.
- Everyday builtins and methods: `pow(base, exp, mod)`, `sum(..., start)`,
  `min`/`max` with `default=`, `zip(..., strict=True)`, `str.split` and
  `str.rsplit` with `maxsplit` (and `sep=None`), `str.replace` with a count,
  `str.removeprefix`/`removesuffix`/`partition`/`rpartition`/`title`/
  `capitalize`/`swapcase`/`casefold`/`center`/`expandtabs`, set comparisons
  (`<=`, `<`, `>=`, `>`) and in-place updates, `set.pop`, `float.is_integer`,
  `int.to_bytes`/`from_bytes`/`bit_count` and `bytes.hex`.

### Changed

- `repr()` of a string containing `'` but no `"` uses double quotes, as in
  CPython.
- `round()` rounds halves to even as CPython does: `round(2.5)` is `2` and
  `round(2.675, 2)` is `2.67` (correctly rounded from the binary value);
  negative `ndigits` work for ints and floats.
- **BREAKING: integer overflow raises `OverflowError` instead of wrapping.**
  Kipferl's integers are 64-bit; CPython's are unbounded. `2**63`, `2**62 * 2`,
  `int('9223372036854775808')`, `1 << 64`, `True + sys.maxsize` and
  `math.factorial(21)` used to return silently wrong numbers and now raise the
  new builtin `OverflowError`. `int()`, `round()` and
  `math.floor`/`ceil`/`trunc` raise `OverflowError` instead of `ValueError` for
  infinities and floats beyond 64 bits. Programs that relied on wrapping, such
  as hash functions that multiply freely, must keep every intermediate result
  within 64 bits, for example by multiplying 32-bit halves: masking afterwards
  does not help, because the operation that overflows raises first
  (`(sys.maxsize * 2) & sys.maxsize` raises).
  `sys.maxsize` is the largest int, 2**63 - 1. Write it, and the smallest
  int, as `sys.maxsize` and `-sys.maxsize - 1`: `2**63 - 1` and `-2**63`
  raise `OverflowError` because `2**63` is computed first. Integer literals
  beyond 64 bits, such as `0xFFFFFFFFFFFFFFFF`, are a `SyntaxError` ("int
  literal is too large"), and `int()` of such text raises `OverflowError`.
  `(-sys.maxsize - 1) // 2`, `range()` near the limits, `int.bit_length()` and
  `math.gcd()` of the smallest int, and `pow(base, exp, mod)` and `round(n, -k)`
  whose intermediate results exceed 64 bits are computed exactly.
- Argument errors use CPython's messages: `f() missing 1 required positional
  argument: 'x'` and `f() takes from 1 to 2 positional arguments but 3 were
  given` replace `f() takes 1 positional arguments but 0 were given` and
  `too many arguments (f)`.

### Fixed

- `items.extend(items)` and `items += items` on a list that has to grow read
  the list after growing had freed it, so the copy could contain garbage or
  crash the process.
- A bare `raise` re-raises the exception being handled from any block inside
  the handler or a `finally` clause (`except E: with lock: raise`), and
  outside a handler raises `RuntimeError: No active exception to reraise`
  when it runs, as in CPython; both were a `SyntaxError`. A function called
  from a handler or `finally` clause (`def reraiser(): raise`) re-raises the
  exception its callers are handling.
- A function or module whose jumps exceed PocketPy's 16-bit offsets, such as
  an `if` around tens of thousands of statements, raises `SyntaxError` ("code
  is too large to compile") instead of aborting the process.
- `json.dumps` indents when combined with `sort_keys=True` or `separators`,
  accepts a string or zero `indent`, and quotes non-string keys as CPython does.
- `{**a, **b}` and `{**a, 'key': value}` merge dicts instead of crashing the
  process, and `[*a, *b]`, `(*a,)` and `{*a}` unpack instead of storing
  internal `star_wrapper` objects.
- `None` is hashable, so `{None: ...}`, `set([None])` and grouping by an
  optional key work.
- A class that defines `__eq__` without `__ne__` no longer fails with `TypeError`;
  `!=` negates `__eq__` as in CPython.
- `print()` and `sys.stdout.write()` output keep program order when piped.
- Custom exceptions can store attributes (`self.code = code` in `__init__`)
  and take keyword arguments; both raised `TypeError`.
- An exception raised while evaluating an `except` clause, such as a misspelled
  exception name, propagates instead of hanging the program.
- `break`, `continue` and `return` inside a `with` block now call the context
  manager's `__exit__`; previously `with open(path) as f: return f.read()`
  left the file open.
- `__exit__` receives `(exc_type, exc_value, traceback)` as in CPython. A
  context manager written as `def __exit__(self, exc_type, exc, tb)` failed
  with `TypeError`, and `contextlib.suppress` did not suppress anything.
  `unittest`'s `assertRaises` context now also exposes `.exception`.

## [0.8.0] - 2026-11-11

The embedded PocketPy interpreter moves from 2.1.3 to 2.2.0, and scripts can no
longer corrupt memory in the ways listed under "Security". Check scripts that
read tracebacks from stdout or compare printed floats.

### Highlights

- **Tracebacks go to stderr**, so stdout holds only what the program printed.
- **Floats print with full precision**: `0.1 + 0.2` prints
  `0.30000000000000004`.
- **Damaged pickles raise `ValueError`.** Crafted data could forge objects or
  read past its end.
- **Kipferl's own output has no colour codes in pipes and files**, and
  `NO_COLOR` turns colours off.
- **Prompts finish when their input ends.** They used a full CPU forever, for
  example in CI or cron.

### Changed

- Update the embedded PocketPy interpreter from 2.1.3 to 2.2.0, with Kipferl's
  patches ported to its new module system. Visible differences:
  - Floats print with full round-trip precision, as in CPython:
    `0.1 + 0.2` prints `0.30000000000000004` instead of `0.3`, and
    `json.dumps` and f-strings follow. Subnormals such as `5e-324` print with
    15 significant digits.
  - `math.floor`, `math.ceil` and `math.trunc` return `int` instead of `float`;
    NaN, infinities and values beyond 64-bit integers raise `ValueError`.
    `math.isinf`, `math.isnan` and `math.isfinite` return `bool`.
  - `abs(-0.0)` is `0.0`; `math.log(x, base)` rounds like CPython.
  - New: `%`-formatting of tuples (`"%s %r" % (a, b)`), `bool` arithmetic,
    `str.splitlines`, iteration over `bytes`, `bin()`, `dict.popitem()`,
    signed `str.zfill`, `inspect.signature`, `typing.override`,
    `typing.TypeGuard` and `typing.TypeIs`. Modules print as `<module 'name'>`.
  - PocketPy's undocumented `linalg` and `colorcvt` modules are gone upstream;
    its new `stdc` raw-memory module and `gc.track`/`gc.untrack` are not
    exposed, because they let scripts corrupt memory, and neither is
    `gc.setup_debug_callback`, which aborts the process when its callback
    raises.
- Startup and the bundled benchmarks are unchanged or slightly faster; the full
  runtime grows by about 66 KB and the core runtime by about 83 KB.
- **Breaking: tracebacks moved to stderr.** An uncaught exception now prints its
  traceback on stderr, as CPython does, instead of stdout; the exit status is
  still 1 and stdout holds only what the program printed. This applies to
  `kipferl run`, `kipferl dev`, `kipferl test`, built applications, and both
  runtime profiles. Scripts or CI jobs that read tracebacks from stdout must
  read stderr instead, for example with `2>&1`.
- Tracebacks no longer show Kipferl's startup frame
  (`exec(__kipferl_code)` in a temporary file) or the loader frames of bundled
  local modules. The remaining frames, their file names, and their line
  numbers are unchanged.
- Kipferl's own CLI output is styled only on a terminal. Piped or redirected
  output, such as `kipferl --version > file`, no longer contains escape codes.
  `NO_COLOR` set to a non-empty value disables styling; `CLICOLOR_FORCE`
  (except `0`) or `FORCE_COLOR` (except `0` and `false`) enable it for pipes;
  `NO_COLOR` wins over both, and `TERM=dumb` counts as no terminal.
- `tui` and `input` add no colours or styles of their own when `NO_COLOR` is
  set to a non-empty value, and `tui.style()` then returns its text unchanged.
  Without `NO_COLOR` their output is unchanged, including in pipes. `ansi`
  always returns the requested codes. `input` previously also treated an
  empty `NO_COLOR` as set.
- The `kipferl new` starters (`cli`, `api`, `interactive`) print their errors
  on stderr instead of stdout and still exit with status 2 (1 for request
  failures). Existing projects keep their generated code.

### Security

- Scripts could corrupt memory through PocketPy: `'a' * (2**32 + 1)` and
  `array2d.array2d(65536, 65537, f)` wrote past their allocations, and
  `pkpy.TValue` built objects from raw addresses. Oversized repetitions and
  grids now raise `ValueError`, and `pkpy.TValue` is no longer available.
  These also affect 0.7.x.
- Scripts could also forge objects or read arbitrary memory through types that
  stayed reachable through `object.__subclasses__()`: the TValue types behind
  `pkpy.TValue` and the static `read`/`write` methods of `stdc`'s memory types.
  Neither exists any more.
- A C method or constructor called through its class trusted the type of its
  first argument, so `dict.clear([1])`, `dict.__new__(list)`,
  `bytearray.__len__([])` or a class that borrowed another type's method
  (`__getitem__ = list.__getitem__`) read or wrote one object as another. They
  now raise `TypeError`, as in CPython.
- `pickle.loads` trusted its input: crafted bytes could forge objects at any
  address, read past the data or overflow the interpreter stack. Malformed
  data now raises `ValueError`; pickles made by `pickle.dumps` load as before.
  As in CPython, a pickle can still call functions, so load only trusted data.
- An object whose size does not fit PocketPy's 32-bit allocation size, such as
  a string of 2 GiB, raises `ValueError` where a script requests it directly
  and otherwise stops the process instead of writing past a short allocation.
  Long lists no longer overflow the byte offsets used to extend or sort them.

### Fixed

- `int(x)` and `round(x)` raise `ValueError` for NaN, infinities and floats
  beyond 64-bit integers, like `math.floor`, instead of returning an arbitrary
  value. `round(x, n)` returns `x` when `n` exceeds its precision instead of
  looping `n` times. `x << n` and `x >> n` raise `ValueError` for negative `n`
  and are 0 or -1 for `n` of 64 or more; 64-bit integer overflow keeps
  wrapping, now by definition rather than by accident of the C compiler.
- Assigning a function's `__doc__`, as `functools.wraps` does, leaked the
  previous docstring.
- A garbage collection while caught exceptions were still referenced could
  read uninitialized memory and crash, seen on Linux. The cause is in
  PocketPy's traceback recording and also affects 0.7.x.
- `input.prompt`, `password`, `select`, `multiselect` and `confirm` finish when
  their input ends instead of polling a closed stdin at full CPU forever. This
  affects scripts run without a terminal (CI, cron, `ssh` without `-t`) and
  injected test keys that run out. Selections and confirmation cancel, as
  Escape does. `prompt` and `password` accept text typed before the end as the
  final line, as with `printf 'alice' | app`, and cancel when nothing was
  typed; Ctrl-D in a terminal now does the same.

## [0.7.4] - 2026-11-10

### Security

- Update the `zip` crate to 9.x, which fixes archive parsing advisories in the
  `zipfile` module and wheel extraction, and `rustls` to 0.23.46 for HTTPS.
  `zipfile` member names are now decoded as UTF-8 whenever they are valid
  UTF-8 and as CP437 otherwise, whatever the entry's UTF-8 flag says. Before,
  the flag decided, as in CPython. Non-ASCII names stored without the flag
  differ when their bytes also form valid UTF-8, mislabelled or genuine CP437.

## [0.7.3] - 2026-11-10

### Added

- A workflow compatibility guide with Verified, Limited, Unsupported, and
  Untested ratings, tested scopes, and explicit platform coverage. Assess all
  44 compilation-complete candidates through real installation; separate the
  15 typing distributions and five dependency bundles from runtime libraries.
- Reviewed package scenarios with CPython controls, locked dependency evidence,
  offline restoration, and detached standalone execution. The released 0.7.2
  macOS ARM64 binary passes the scoped tzdata and trove-classifiers data workflows.
  Add their exact tested artifacts to the source CLI catalog.
- A ranked support roadmap for 100 application-oriented packages, with useful
  workflows, concrete acceptance tests, current blockers, and explainable scores.
- `kipferl deps verified` lists the tested package versions and behavior scopes
  matching the CLI's embedded runtime and platform; `--json` exports their evidence.
- A source-built Nix flake: `nix profile add github:niklas-heer/kipferl`. It
  follows `main`, so it can be ahead of the latest release.

### Fixed

- Skip transitive test/docs requirements that cannot activate without extras,
  consistently during dependency resolution and offline lock validation. Keep
  active or ambiguous conditions rejected; preserve original wheel metadata.
- Accept Python null-prefixed and three-digit octal escapes in native regular
  expressions across search, findall, substitution, and splitting. Numeric
  backreferences, short nonzero class escapes, and surrogate patterns remain
  unsupported. This clears a real character-class blocker without promoting
  packages whose remaining patterns still fail.

## [0.7.2] - 2026-09-05

### Fixed

- Reaudit all 1,000 pinned popular projects on the current runtime and update
  the CLI's embedded full report and exact syntax-blocker catalog.
- Bind each release CLI to a fresh audit of its own native runtime and target.
  Validate complete coverage, metadata pins, hashes, and derived exports before
  packaging, and verify the embedded report in published-binary smoke tests.
- Publish per-platform audit JSON, CSV, and syntax catalogs with checksums.
- Refresh the documentation and website with the rerun and comparison: the
  candidate retains 44 compilation-complete distributions, 24 with Python
  source, and no changed first blockers. These remain behaviorally unverified.

### Development

- Check in the original 999 available package metadata pins and explicitly
  record the missing ddtrace pin. Reuse verified downloads, never old compiler
  results, when producing release audits.

## [0.7.1] - 2026-09-05

### Fixed

- Replace the old line-art project banner with the canonical Kipferl banner.
- Complete the previously announced rename transition: use `kipferl` imports,
  commands, download names, and `KIPFERL_*` environment variables. Retire the
  deprecated command/download aliases and test-key variable.
- Check branding in source, filenames, and the obsolete line-art logo in CI.
- Refresh the website and all demo formats using the published 0.7.1 CLI.

### Upgrade notes

- Update old project imports and shell configuration to the canonical names
  before upgrading. The v1 universal executable bytes remain compatible;
  existing standalone applications continue to run.
- Runtime-bound dependency locks need refreshing after the runtime changes.
  Re-run `kipferl add` for declared requirements, review the lock, and test.

## [0.7.0] - 2026-09-05

Kipferl can install pure-Python packages from PyPI and create new projects from
a template.

### Highlights

- **`kipferl add`** installs packages and locks their exact files.
  `sync --locked` restores them offline.
- **`kipferl new --template`** creates a project with tests, editor stubs and a
  `kipferl.json`.
- **Builds include your own modules**, and `--asset` adds files and folders.
- **Errors name your original files and line numbers**.

### Added

- Native dotted imports with parent initialization, root/alias binding, circular
  imports, failure retries, and preserved globals from failed attempts.
- Exact per-platform release catalogs and package smoke reports verify online
  installation, locked offline restoration, and detached standalone execution.
- Trailing commas in parenthesized imports and function/lambda parameters,
  and adjacent plain strings/bytes, including default values.
- A reproducible top-1,000 package audit, ranked CLI/website views, and a
  before/after comparison. The first language patches increase source-bearing
  compilation-complete candidates from 12 to 20; dotted imports raise this to
  24 (44 total including zero-source distributions). These remain unverified
  and tied to the historical audit runtime, separately from release evidence.

- PyPI pure-Python wheel dependencies with `kipferl add`, exact artifact/runtime
  locks, offline `sync --locked`, compatibility catalog and installed-file checks.
  The initial catalog contains ten distribution versions with scoped test or
  blocker evidence. Unknown artifacts require explicit acceptance; native
  extensions, source builds, extras, and environment markers are unsupported.
- Installed package imports, resources, and license metadata flow through run,
  test, and standalone builds; new editor configurations include package paths.
- Portable builds include local Python modules and packages, follow their
  dependencies when selecting a runtime, and support explicit `--asset` files
  and directories. Build-time checks catch unsupported imports and syntax.
- `kipferl new --template cli|api|interactive` creates a runnable project with
  editor stubs, a README, tests, and a `kipferl.json` configuration.
- Project defaults let `run`, `dev`, `build`, and `test` work without repeating
  paths, including from nested project directories.
- Ordinary `test_*.py` project tests and Bash, Zsh, and Fish completions.
- Four executable recipes for CSV summaries, HTTP API clients, repository
  summaries, and report generation, checked against their documentation in CI.

### Changed

- Dynamic `__import__("http.client")` returns root `http`, following Python.
  Use a child-module alias or a nonempty positional fromlist when needed.
- Dependency locks identify exact runtime bytes and target. After an upgrade,
  rerun `kipferl add` for declared requirements, review the lock, and test the app.

### Fixed

- Package and bundle syntax checks use nonexecuting module compilation.
  Generated wrappers preserve module globals and original traceback filenames.

- Prevent callback-driven heap and iterator mutations from using invalid values;
  preserve comparator exceptions and snapshot containers before deepcopy hooks.
- Handle Unicode regex replacement escapes, oversized byte arrays, and negative
  iterator ranges without panicking. Reject finite values overflowing struct f32.
- Avoid overflowing median/progress calculations and long-version logo padding.
  Validate terminal dimensions and cap rule output at one million columns.

- Reject malformed non-ASCII download checksums without panicking. Report corrupt
  embedded runtimes and missing build assets with contextual errors.
- Reject extreme HTTP timeouts without aborting across FFI. Correct frexp/ldexp
  at float boundaries, atanh endpoint/NaN handling, and negative fractional times.
- Return structured VM metadata errors for C ABI length overflow. Remove
  unchecked format/loader slicing and move cache buffers off small worker stacks.

- Runtime errors identify original Python files and line numbers; application
  arguments and `sys.exit()` statuses survive development and packaged runs.
- Validate complete cached runtime and script contents, repairing same-size
  corruption and stale standalone payloads beyond the legacy hash sample.
- Build outputs are written atomically, preserving the previous artifact on
  failure and replacing output symlinks without changing their targets.
- Enforce the script size limit while reading, handle multiline legacy imports,
  and quote generated project names safely in Python source.
- Correct in-memory buffer seeking, line hints, closed-state errors, integer
  arguments, and empty/sparse writes; avoid quadratic work when appending.
- Preserve captured subprocess output after `wait()`, honor `Popen(text=True)`,
  and return the actual negative signal number for terminated processes.
- Compatibility checks now reject crashed processes, missing fixtures, and
  invalid runtimes. Vision reports retain timeout and benchmark failures,
  support single-sample runs, and include the supported TOML fixture.

### Development

- Add pinned Bacon, nextest, watchexec, and optional cargo-seek through mise;
  configure failure navigation, zero retries, slow/leaked-process detection,
  and CI JUnit reports. Add Criterion 0.8.2 as a loader-only development dependency.
- Enforce every requested Clippy restriction, pedantic, and nursery across the
  workspace. Require a clean full/core audit and publish all narrowly justified
  exceptions with their reasons; reject blanket groups and unexplained exceptions.

- Include Rust Analyzer and standard-library sources in the pinned setup;
  explicitly check all Rust features and targets in the shared CI task.
- Reject debug/placeholder macros and unchecked time subtraction in workspace
  Clippy. Forbid unsafe code in the format crate and document error contracts
  with executable API examples.
- Replace the justfile with mise tasks, exact development tool pins, a
  multiplatform tool lockfile, and shared local/CI setup for Rust and the website.

- Add regression coverage across CLI, loader, runtime, and test runners,
  including 56 additional I/O and subprocess compatibility checks.
- Correct CPython fixture inputs and skip Kipferl-only extensions on the host,
  so compatibility baselines complete on the CI Python version.
- Run development and release tooling tests in both `mise run check` and CI.
- Document focused runtime checks and the prebuilt CLI asset workflow.

## [0.6.0] - 2026-08-05

The project has a new name, Kipferl. Its commands, loader and native modules are
now written in Rust.

### Highlights

- **Small apps**: a build uses a small runtime if the program needs no more. A
  minimal app for Apple Silicon is about 70% smaller than with the full runtime.
- **`kipferl dev`** restarts your program when a file changes.
- **Menus in the terminal** with `input.select` and `input.multiselect`.
- **YAML, TOML and KDL** files can be read, next to JSON, XML, CSV and INI.
- **Checksums** come with every release file for macOS and Linux.

### Added

- Profile-based tree shaking selects a small core runtime or the complete
  runtime from static imports without requiring a user Rust toolchain.
- `--full-runtime` provides an explicit conservative override for universal
  builds.
- `kipferl dev` watches project and extra paths with native filesystem events,
  debounces editor bursts, and restores terminal state between restarts.
- Ratatui-backed `input.select` and `input.multiselect` provide responsive,
  accessible interaction while preserving terminal scrollback.
- Maintained Rust parsers provide YAML 1.2, TOML, and KDL 2.0 alongside the
  existing JSON, XML, CSV, and INI/CFG APIs.
- HTTPS, SQLite, archive, cryptographic, filesystem, process, and terminal
  capabilities are available through the curated runtime.
- macOS ARM64/x86_64 and static-musl Linux ARM64/x86_64 release assets include
  adjacent SHA-256 checksums.

### Changed

- Renamed the project, repository, binary, packages, and public site from
  μcharm/ucharm to Kipferl.
- Reimplemented the production CLI, universal loader, PocketPy host, and native
  modules in stable Rust; PocketPy remains the embedded C runtime.
- Replaced handwritten HTTP and archive internals with feature-minimal,
  maintained Rust libraries while preserving the Python-facing API.
- Updated the README, website, command documentation, templates, examples,
  benchmarks, and migration retrospective for the Rust architecture.

### Performance

- The four tree-shaken core runtimes are 1,130,352–1,349,904 bytes, 72.2–76.6%
  smaller than their full-runtime counterparts.
- A minimal Apple Silicon standalone app is 1,450,837 bytes, 69.9% smaller than
  the 4,817,925-byte full-runtime build.
- The measured Apple Silicon core app starts in 7.679 ms median and 8.433 ms
  p95 over 100 runs.

### Compatibility

- Passes all 1,669 of our own module checks. Correction, December 2026: these
  checks also accepted results that differ from CPython, so they do not show
  that Kipferl is compatible.
- Preserves the Kipferl v1 standalone application format.
- Accepts legacy `from ucharm ...` source and environment variables, publishes
  temporary `ucharm-*` assets, and installs a deprecated `ucharm` command alias
  for the 0.6 transition.

[0.7.0]: https://github.com/niklas-heer/kipferl/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/niklas-heer/kipferl/compare/v0.5.0...v0.6.0

[0.7.1]: https://github.com/niklas-heer/kipferl/compare/v0.7.0...v0.7.1

[0.7.2]: https://github.com/niklas-heer/kipferl/compare/v0.7.1...v0.7.2

[0.7.3]: https://github.com/niklas-heer/kipferl/compare/v0.7.2...v0.7.3

[0.7.4]: https://github.com/niklas-heer/kipferl/compare/v0.7.3...v0.7.4

[0.8.0]: https://github.com/niklas-heer/kipferl/compare/v0.7.4...v0.8.0

[0.9.0]: https://github.com/niklas-heer/kipferl/compare/v0.8.0...v0.9.0

[0.9.1]: https://github.com/niklas-heer/kipferl/compare/v0.9.0...v0.9.1

[0.9.2]: https://github.com/niklas-heer/kipferl/compare/v0.9.1...v0.9.2

[0.9.3]: https://github.com/niklas-heer/kipferl/compare/v0.9.2...v0.9.3

[0.9.4]: https://github.com/niklas-heer/kipferl/compare/v0.9.3...v0.9.4

[0.9.5]: https://github.com/niklas-heer/kipferl/compare/v0.9.4...v0.9.5

[0.9.6]: https://github.com/niklas-heer/kipferl/compare/v0.9.5...v0.9.6

[0.9.7]: https://github.com/niklas-heer/kipferl/compare/v0.9.6...v0.9.7

[0.11.1]: https://github.com/niklas-heer/kipferl/compare/v0.11.0...v0.11.1
[0.11.0]: https://github.com/niklas-heer/kipferl/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/niklas-heer/kipferl/compare/v0.9.7...v0.10.0
