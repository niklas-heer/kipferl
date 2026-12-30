"""Public names for types that Python only hands out as return values.

Each expression runs in both runtimes. It may use the module named before the first dot of the key.
"""

RETURNED = {
    "hashlib.HASH": "hashlib.sha256()",
    "csv.Reader": "csv.reader([])",
    "csv.Writer": "csv.writer(io.StringIO())",
    "functools.CacheWrapper": "functools.lru_cache(maxsize=2)(len)",
    "tempfile.TemporaryFileWrapper": "tempfile.NamedTemporaryFile()",
    "argparse.SubParsersAction": "argparse.ArgumentParser().add_subparsers()",
    "argparse.ArgumentGroup": "argparse.ArgumentParser().add_argument_group('g')",
    "contextlib.GeneratorContextManager": "contextlib.contextmanager(lambda: iter([1]))()",
    "os.Environ": "os.environ",
    "sys.TextIO": "sys.stdout",
    "builtins.generator": "(x for x in [])",
    "builtins.function": "(lambda: None)",
    "builtins.dict_keys": "{}.keys()",
    "builtins.dict_values": "{}.values()",
    "builtins.dict_items": "{}.items()",
    "builtins.TextFile": "open('/dev/null', 'r')",
    "builtins.BinaryFile": "open('/dev/null', 'rb')",
}
IMPORTS = {"csv.Writer": ("csv", "io")}


def modules_for(name: str) -> tuple[str, ...]:
    module = name.partition(".")[0]
    return IMPORTS.get(name, () if module == "builtins" else (module,))
