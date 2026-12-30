"""What the inventory looks at. Reviewed by people; everything else about it is generated."""

from .returned import RETURNED

# Modules listed name by name. A standard module that Kipferl ships and that is absent here makes `run.py status` fail.
DETAILED = """
__future__ abc argparse array atexit base64 binascii bisect builtins calendar cmath collections collections.abc concurrent.futures configparser
contextlib copy csv dataclasses datetime decimal difflib dis enum errno fileinput fnmatch fractions functools gc getopt getpass glob grp gzip hashlib heapq hmac html
http http.client importlib inspect io itertools json keyword linecache logging math operator optparse os os.path pathlib
pickle platform posixpath pprint pwd queue random re reprlib secrets shlex shutil signal sqlite3 stat statistics string struct subprocess sys tarfile
tempfile textwrap threading time tomllib traceback types typing unicodedata unittest urllib urllib.error urllib.parse
urllib.request uuid warnings xml xml.etree xml.etree.ElementTree zipfile zlib zoneinfo
""".split()

# Not useful in a command-line program, or only for CPython's own tests. The names of posix are listed under os, as its documentation says.
IGNORED = set("antigravity idlelib lib2to3 this turtle turtledemo test msilib nt ntpath winreg winsound msvcrt posix pydoc_data".split())

# Documented names that the module leaves out of __all__.
ALSO_PUBLIC = {
    "configparser": ["Error"], "contextlib": ["AsyncContextDecorator"], "enum": ["show_flag_values"],
    "http.client": ["HTTPMessage", "HTTPS_PORT", "HTTP_PORT", "parse_headers"],
    "logging": ["logAsyncioTasks", "logMultiprocessing", "logProcesses", "logThreads"],
    "os": ["PathLike", "supports_dir_fd", "supports_effective_ids", "supports_fd", "supports_follow_symlinks"],
    "re": ["DEBUG"], "shutil": ["ReadError"], "subprocess": ["list2cmdline"], "tempfile": ["template"], "traceback": ["print_list"],
    "warnings": ["WarningMessage"],
}

# Instances to look at. An attribute such as os.stat_result.st_mode may exist on the instance only. Their methods are never called.
INSTANCES = {
    "builtins.UnicodeDecodeError": "UnicodeDecodeError('utf-8', b'a', 0, 1, 'm')",
    "builtins.UnicodeEncodeError": "UnicodeEncodeError('utf-8', 'a', 0, 1, 'm')",
    "builtins.UnicodeTranslateError": "UnicodeTranslateError('a', 0, 1, 'm')",
    "builtins.enumerate": "enumerate([])",
    "builtins.filter": "filter(None, [])",
    "builtins.map": "map(len, [])",
    "builtins.memoryview": "memoryview(b'a')",
    "builtins.object": "object()",
    "builtins.property": "property(len)",
    "builtins.reversed": "reversed([])",
    "builtins.staticmethod": "staticmethod(len)",
    "builtins.zip": "zip()",
    "contextlib.nullcontext": "contextlib.nullcontext()",
    "csv.DictWriter": "csv.DictWriter(io.StringIO(), ['a'])",
    "dataclasses.Field": "dataclasses.field()",
    "difflib.Match": "difflib.Match(0, 0, 0)",
    "difflib.SequenceMatcher": "difflib.SequenceMatcher()",
    "http.client.HTTPSConnection": "http.client.HTTPSConnection('127.0.0.1', 9)",
    "inspect.Parameter": "inspect.signature(lambda a: a).parameters['a']",
    "inspect.Signature": "inspect.signature(lambda a: a)",
    "io.BufferedRandom": "open('/dev/null', 'r+b')",
    "io.BufferedReader": "open('/dev/null', 'rb')",
    "io.BufferedWriter": "open('/dev/null', 'wb')",
    "io.FileIO": "open('/dev/null', 'rb', 0)",
    "io.TextIOWrapper": "open('/dev/null')",
    "itertools.chain": "itertools.chain()",
    "itertools.count": "itertools.count()",
    "itertools.cycle": "itertools.cycle([])",
    "itertools.repeat": "itertools.repeat(1)",
    "logging.LogRecord": "logging.LogRecord('n', 20, 'p', 1, 'm', (), None)",
    "os.DirEntry": "next(os.scandir('.'))",
    "os.stat_result": "os.stat('.')",
    "os.statvfs_result": "os.statvfs('.')",
    "os.terminal_size": "os.terminal_size((80, 24))",
    "os.times_result": "os.times()",
    "os.uname_result": "os.uname()",
    "sqlite3.Row": "sqlite3.Row(sqlite3.connect(':memory:').cursor(), ())",
    "tarfile.TarFile": "tarfile.TarFile(fileobj=io.BytesIO(), mode='w')",
    "tarfile.TarInfo": "tarfile.TarInfo('n')",
    "threading.Event": "threading.Event()",
    "time.struct_time": "time.gmtime(0)",
    "types.CodeType": "(lambda: None).__code__",
    "types.MappingProxyType": "types.MappingProxyType({})",
    "types.MethodType": "types.MethodType(len, 'a')",
    "types.NotImplementedType": "NotImplemented",
    "types.SimpleNamespace": "types.SimpleNamespace(a=1)",
    "unittest.TestLoader": "unittest.TestLoader()",
    "unittest.TestResult": "unittest.TestResult()",
    "unittest.TestSuite": "unittest.TestSuite()",
    "urllib.parse.ParseResult": "urllib.parse.urlparse('http://a/b')",
    "urllib.parse.SplitResult": "urllib.parse.urlsplit('http://a/b')",
    "zipfile.ZipFile": "zipfile.ZipFile(io.BytesIO(), 'w')",
    "zipfile.ZipInfo": "zipfile.ZipInfo('n')",
}

# Expressions that make a receiver for method probes. Without one, a method's signature stays unknown.
SAMPLES = {
    "argparse.ArgumentParser": "argparse.ArgumentParser(prog='p')",
    "argparse.Namespace": "argparse.Namespace(a=1)",
    "array.array": "array.array('i', [1])",
    "builtins.BaseException": "BaseException('m')",
    "builtins.Exception": "Exception('m')",
    "builtins.BaseExceptionGroup": "BaseExceptionGroup('m', [ValueError(1)])",
    "builtins.ExceptionGroup": "ExceptionGroup('m', [ValueError(1)])",
    "builtins.OSError": "OSError(2, 'm')",
    "builtins.bool": "True",
    "builtins.bytearray": "bytearray(b'a')",
    "builtins.bytes": "b'a'",
    "builtins.complex": "complex(1, 2)",
    "builtins.dict": "{'a': 1}",
    "builtins.float": "1.5",
    "builtins.frozenset": "frozenset([1])",
    "builtins.int": "7",
    "builtins.list": "[1]",
    "builtins.memoryview": "memoryview(b'ab')",
    "builtins.property": "property(len)",
    "builtins.range": "range(3)",
    "builtins.set": "set([1])",
    "builtins.slice": "slice(1, 2)",
    "builtins.str": "'a'",
    "builtins.tuple": "(1,)",
    "collections.ChainMap": "collections.ChainMap({'a': 1})",
    "collections.Counter": "collections.Counter('ab')",
    "collections.OrderedDict": "collections.OrderedDict([('a', 1)])",
    "collections.defaultdict": "collections.defaultdict(int)",
    "collections.deque": "collections.deque([1])",
    "configparser.ConfigParser": "configparser.ConfigParser()",
    "csv.DictReader": "csv.DictReader(['a', '1'])",
    "datetime.date": "datetime.date(2024, 1, 2)",
    "datetime.datetime": "datetime.datetime(2024, 1, 2, 3, 4, 5)",
    "datetime.time": "datetime.time(1, 2, 3)",
    "datetime.timedelta": "datetime.timedelta(1)",
    "datetime.timezone": "datetime.timezone(datetime.timedelta(0))",
    "decimal.Decimal": "decimal.Decimal('1.5')",
    "fractions.Fraction": "fractions.Fraction(1, 2)",
    "functools.partial": "functools.partial(len, 'a')",
    "hmac.HMAC": "hmac.new(b'k', b'm', 'sha256')",
    "http.client.HTTPConnection": "http.client.HTTPConnection('127.0.0.1', 9)",
    "io.BytesIO": "io.BytesIO(b'a')",
    "io.StringIO": "io.StringIO('a')",
    "json.JSONDecodeError": "json.JSONDecodeError('m', 'd', 0)",
    "json.JSONDecoder": "json.JSONDecoder()",
    "json.JSONEncoder": "json.JSONEncoder()",
    "logging.Formatter": "logging.Formatter()",
    "logging.Handler": "logging.Handler()",
    "logging.Logger": "logging.Logger('n')",
    "logging.StreamHandler": "logging.StreamHandler()",
    "pathlib.Path": "pathlib.Path('probe-dir/a.txt')",
    "pathlib.PurePath": "pathlib.PurePath('a/b')",
    "pathlib.PurePosixPath": "pathlib.PurePosixPath('a/b')",
    "random.Random": "random.Random(1)",
    "re.Match": "re.match('a', 'a')",
    "re.Pattern": "re.compile('a')",
    "sqlite3.Connection": "sqlite3.connect(':memory:')",
    "sqlite3.Cursor": "sqlite3.connect(':memory:').cursor()",
    "string.Formatter": "string.Formatter()",
    "string.Template": "string.Template('$a')",
    "struct.Struct": "struct.Struct('i')",
    "subprocess.CalledProcessError": "subprocess.CalledProcessError(1, ['x'])",
    "subprocess.CompletedProcess": "subprocess.CompletedProcess(['x'], 0)",
    "subprocess.Popen": "subprocess.Popen(['true'])",
    "subprocess.TimeoutExpired": "subprocess.TimeoutExpired(['x'], 1)",
    "tempfile.TemporaryDirectory": "tempfile.TemporaryDirectory()",
    "textwrap.TextWrapper": "textwrap.TextWrapper()",
    "threading.Thread": "threading.Thread(target=len, args=('a',))",
    "unittest.TestCase": "unittest.TestCase()",
    "urllib.request.Request": "urllib.request.Request('http://localhost/')",
    "uuid.UUID": "uuid.UUID(int=1)",
    "xml.etree.ElementTree.Element": "xml.etree.ElementTree.Element('a')",
    "xml.etree.ElementTree.ElementTree": "xml.etree.ElementTree.ElementTree(xml.etree.ElementTree.Element('a'))",
    **{name: expression for name, expression in RETURNED.items()},
}

# Calling these with a fitting number of arguments would end, block or fork the probe.
NEVER_CALL = {
    "asyncio.run", "builtins.breakpoint", "builtins.exit", "builtins.help", "builtins.input", "builtins.quit", "faulthandler", "getpass.getpass",
    "logging.shutdown", "os._exit", "os.abort", "os.fork", "os.forkpty", "os.wait", "os.wait3", "os.wait4", "os.waitid", "os.waitpid", "os.closerange",
    "os.setsid", "os.setpgrp", "os.sync", "os.times", "select.select", "signal.pause", "signal.sigwait", "signal.sigwaitinfo", "signal.sigtimedwait",
    "signal.default_int_handler", "sys.breakpointhook", "sys.exit", "sys.TextIO.close", "sys.TextIO.detach", "sys.settrace", "sys.setprofile", "threading.settrace", "threading.setprofile",
    "threading.settrace_all_threads", "threading.setprofile_all_threads", "timeit.main", "timeit.default_timer", "unittest.main",
    "threading.main_thread", "warnings.resetwarnings", "warnings.simplefilter",
}

# These pass their extra keywords on, so inspect does not show them.
FORWARDS = {name: "subprocess.Popen" for name in ("subprocess.run", "subprocess.call", "subprocess.check_call", "subprocess.check_output")}

# CPython has no signature for these, so inspect does not show their keywords. A test looks for more in their documentation.
KEYWORDS = {
    **dict.fromkeys(("binascii.b2a_hex", "binascii.hexlify"), ("bytes_per_sep", "data", "sep")),
    **dict.fromkeys(("builtins.AttributeError", "dataclasses.FrozenInstanceError"), ("name", "obj")),
    **dict.fromkeys(("builtins.ImportError", "builtins.ModuleNotFoundError"), ("name", "path")),
    **dict.fromkeys(("builtins.NameError", "builtins.UnboundLocalError"), ("name",)),
    **dict.fromkeys(("builtins.bytes", "builtins.bytearray", "uuid.bytes_"), ("encoding", "errors", "source")),
    **dict.fromkeys(("builtins.bytes.hex", "builtins.bytearray.hex", "builtins.memoryview.hex"), ("bytes_per_sep", "sep")),
    **dict.fromkeys(("builtins.int", "uuid.int_"), ("base",)),
    **dict.fromkeys(("builtins.max", "builtins.min"), ("default", "key")),
    **dict.fromkeys(("builtins.str", "typing.Text"), ("encoding", "errors", "object")),
    "builtins.memoryview.cast": ("format", "shape"),
    "builtins.zip": ("strict",),
    "collections.OrderedDict.pop": ("default", "key"),
    "collections.deque": ("iterable", "maxlen"),
    **dict.fromkeys(("datetime.date", "datetime.date.replace", "sqlite3.Date"), ("day", "month", "year")),
    **dict.fromkeys(("datetime.datetime", "datetime.datetime.replace", "sqlite3.Timestamp"), ("day", "fold", "hour", "microsecond", "minute", "month", "second", "tzinfo", "year")),
    **dict.fromkeys(("datetime.time", "datetime.time.replace", "sqlite3.Time"), ("fold", "hour", "microsecond", "minute", "second", "tzinfo")),
    "datetime.datetime.astimezone": ("tz",),
    "datetime.datetime.combine": ("date", "time", "tzinfo"),
    "datetime.datetime.fromtimestamp": ("timestamp", "tz"),
    "datetime.datetime.isoformat": ("sep", "timespec"),
    "datetime.time.isoformat": ("timespec",),
    "datetime.timedelta": ("days", "hours", "microseconds", "milliseconds", "minutes", "seconds", "weeks"),
    "datetime.timezone": ("name", "offset"),
    "itertools.product": ("repeat",),
    "itertools.repeat": ("object", "times"),
    "itertools.zip_longest": ("fillvalue",),
    **dict.fromkeys(("os.posix_spawn", "os.posix_spawnp"), ("file_actions", "resetids", "scheduler", "setpgroup", "setsid", "setsigdef", "setsigmask")),
    "os.register_at_fork": ("after_in_child", "after_in_parent", "before"),
    "os.utime": ("dir_fd", "follow_symlinks", "ns", "path", "times"),
    **dict.fromkeys(("sqlite3.Connection", "sqlite3.connect"), ("autocommit", "cached_statements", "check_same_thread", "database", "detect_types", "factory", "isolation_level", "timeout", "uri")),
    "sqlite3.Connection.cursor": ("factory",),
    "sys.getsizeof": ("default", "object"),
    "sys.set_asyncgen_hooks": ("finalizer", "firstiter"),
    "typing.ParamSpec": ("bound", "contravariant", "covariant", "infer_variance", "name"),
    "typing.TypeAliasType": ("name", "type_params", "value"),
    "typing.TypeVar": ("bound", "contravariant", "covariant", "infer_variance"),  # and name, but its error does not show that
    "warnings.warn": ("category", "message", "skip_file_prefixes", "source", "stacklevel"),
    "warnings.warn_explicit": ("category", "filename", "lineno", "message", "module", "module_globals", "registry", "source"),
    "xml.etree.ElementTree.XMLParser": ("encoding", "target"),
}

# CPython has no signature for these either, and calling them does not show how many arguments they take: they look at the type of the first
# argument before they miss the others, or the probe stops too early.
COUNTS = {
    **dict.fromkeys(("datetime.date", "sqlite3.Date", "datetime.date.fromisocalendar", "datetime.datetime.fromisocalendar", "struct.pack_into"), [3]),
    **dict.fromkeys(("datetime.datetime", "sqlite3.Timestamp"), [3, 4, 5, 6, 7, 8]),
    **dict.fromkeys(("datetime.time", "datetime.time.replace", "sqlite3.Time"), [0, 1, 2, 3, 4, 5]),
    **dict.fromkeys(("sqlite3.Connection", "sqlite3.connect"), [1, 2, 3, 4, 5, 6, 7, 8]),
    "datetime.datetime.combine": [2, 3],
    "datetime.datetime.replace": [0, 1, 2, 3, 4, 5, 6, 7, 8],
    "datetime.timedelta": [0, 1, 2, 3, 4, 5, 6, 7],
    "datetime.tzinfo": [0],
    "os.DirEntry": [],
    "struct.Struct.pack_into": [2, 3],
    "threading.local": [0],
    "typing.TypeVar": [1, 3],
    "warnings.warn_explicit": [4, 5, 6, 7, 8],
}

# Public dunder methods that programs rely on through syntax or built-in functions.
# Forms of a call that Kipferl refuses on purpose, each with a reason. STATUS.md shows it. The gate fails for any other refused form, and for
# a line that is no longer needed. See `run.py forms --refused`.
REFUSED = {
    "builtins.compile": ("_feature_version=", "a private argument for the tests of CPython"),
    "builtins.exec": ("closure=", "only for code objects of functions, which Kipferl does not have"),
    "copy.deepcopy": ("3 _nil=", "a private argument that CPython passes to itself"),
    "dis.dis": ("0 adaptive= depth= file= show_caches= x=", "the bytecode of Kipferl is another one, so its listing can never match"),
    "inspect.Signature": ("__validate_parameters__=", "a private argument that CPython passes to itself"),
    "json.JSONDecoder.decode": ("2 _w=", "a private argument for the pattern that skips spaces"),
    "os.mkfifo": ("dir_fd=", "paths relative to an open folder are rare for a pipe"),
    "os.mknod": ("dir_fd=", "paths relative to an open folder are rare for a device file"),
    "typing.ForwardRef": ("2 3 is_argument= is_class= module=", "typing makes these objects itself, and a script hardly ever does"),
    "typing.ParamSpec": ("contravariant= covariant= infer_variance=", "only a type checker reads them"),
    "unittest.TestResult": ("1 2 3 descriptions= stream= verbosity=", "CPython ignores them too. They are there for subclasses"),
}
# Exception classes with another base or identity than in CPython, each with a reason. STATUS.md shows it, and the gate fails for any other.
EXCEPTIONS: dict[str, str] = {
    "calendar.IllegalMonthError": "a class has only one base, so `except IndexError` does not catch it, and `except ValueError` does",
    "io.UnsupportedOperation": "a class has only one base, so `except ValueError` does not catch it, and `except OSError` does",
}
PROTOCOLS = """
__iter__ __next__ __reversed__ __len__ __contains__ __getitem__ __setitem__ __delitem__ __missing__ __enter__ __exit__ __call__ __eq__ __ne__ __lt__
__le__ __gt__ __ge__ __hash__ __bool__ __int__ __float__ __index__ __complex__ __round__ __abs__ __neg__ __pos__ __invert__ __add__ __radd__ __iadd__
__sub__ __rsub__ __mul__ __rmul__ __truediv__ __rtruediv__ __floordiv__ __rfloordiv__ __mod__ __rmod__ __divmod__ __pow__ __rpow__ __and__ __or__
__ror__ __ior__ __xor__ __lshift__ __rshift__ __str__ __repr__ __format__ __bytes__ __fspath__ __aiter__ __anext__ __aenter__ __aexit__ __await__
""".split()

# One small program per ast node. The key must appear when CPython parses it.
SYNTAX = {
    "AnnAssign": "x: int = 1", "Assert": "assert True, 'm'", "Assign": "x = y = 1", "AsyncFor": "async def f():\n    async for x in y: pass",
    "AsyncFunctionDef": "async def f(): pass", "AsyncWith": "async def f():\n    async with x as y: pass", "Attribute": "x = str.upper",
    "AugAssign": "x = 1\nx += 1", "Await": "async def f(): await x", "BinOp": "x = 1 + 2", "BoolOp": "x = 1 and 2 or 3", "Break": "while True: break",
    "Call": "len('a')", "ClassDef": "class A(object, metaclass=type): pass", "Compare": "x = 1 < 2 <= 3", "Constant": "x = 1", "Continue": "for x in []: continue",
    "Delete": "x = 1\ndel x", "Dict": "x = {'a': 1, **{}}", "DictComp": "x = {k: 1 for k in 'ab'}", "ExceptHandler": "try: pass\nexcept ValueError as e: pass",
    "Expr": "1", "For": "for x in []: pass\nelse: pass", "FormattedValue": "x = f'{1!r:>{4}}'", "FunctionDef": "def f(a, /, b, *c, d=1, **e) -> int: pass",
    "GeneratorExp": "x = (y for y in [])", "Global": "def f():\n    global x", "If": "if 1: pass\nelif 2: pass\nelse: pass", "IfExp": "x = 1 if 2 else 3",
    "Import": "import json as j", "ImportFrom": "from json import (loads as l, dumps)", "JoinedStr": "x = f'a{1}'", "Lambda": "x = lambda a, *b, c=1: a",
    "List": "x = [1, *[2]]", "ListComp": "x = [a for a in [1] if a]", "Match": "match 1:\n    case 1: pass", "MatchAs": "match 1:\n    case x if x: pass",
    "MatchClass": "match 1:\n    case int(real=1): pass", "MatchMapping": "match {}:\n    case {'a': 1, **r}: pass", "MatchOr": "match 1:\n    case 1 | 2: pass",
    "MatchSequence": "match [1]:\n    case [1, _]: pass", "MatchSingleton": "match 1:\n    case None: pass", "MatchStar": "match [1]:\n    case [1, *r]: pass",
    "MatchValue": "match 1:\n    case 1: pass", "MatMult": "class A:\n    def __matmul__(self, o): return 1\nx = A() @ A()", "NamedExpr": "print(x := 1)",
    "Nonlocal": "def f():\n    x = 1\n    def g():\n        nonlocal x", "Pass": "pass", "Raise": "def f(): raise ValueError from None", "Return": "def f(): return 1",
    "Set": "x = {1, *[2]}", "SetComp": "x = {a for a in [1]}", "Slice": "x = [1][0:1:1]", "Starred": "a, *b = [1, 2]", "Subscript": "x = [1][0]",
    "Try": "try: pass\nexcept: pass\nelse: pass\nfinally: pass", "TryStar": "try: pass\nexcept* ValueError: pass", "Tuple": "x = 1, 2", "TypeAlias": "type X = int",
    "TypeVar": "def f[T](x: T): pass", "TypeVarTuple": "def f[*T](*x: *T): pass", "ParamSpec": "def f[**P](): pass", "UnaryOp": "x = not -1", "While": "while False: pass\nelse: pass",
    "With": "with open('/dev/null') as a, open('/dev/null') as b: pass", "Yield": "def f(): yield 1", "YieldFrom": "def f(): yield from []",
}
