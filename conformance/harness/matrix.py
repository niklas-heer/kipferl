"""Compare the core of the language with CPython: every operator, built-in function, method, one-method object and syntax node.

Nothing here says what is right. matrix_values.py lists values and uses, this file combines them, and CPython decides. A table is one
construct such as `x + y` with an axis of values for each letter. One process runs many tables. When it dies or hangs, the combination
that killed it is found and the rest goes on.
"""

import concurrent.futures
import itertools
import json
from pathlib import Path
from typing import NamedTuple

from . import matrix_values as data
from . import syntax, syntax_values
from .case import Case
from .execute import Program, run

ROWS_AT_ONCE = 12000  # combinations in one process
PROGRAM_WEIGHT = 5  # a whole program takes longer than an expression
MEMORY_KB = 3_000_000
TIMEOUT = 30  # seconds for one process, which normally needs less than one
HANG_AFTER = 5  # seconds for the rest of one row, after its process died or hung
PRELUDE = r'''
def make(code):
    space = globals()
    exec(code, space)
    return space["made"]

def name_of(value):
    return type(value).__name__

def one_line(text):
    return text.replace("\\", "\\\\").replace("\n", "\\n").replace("\x1f", "\\x1f").replace("\x1e", "\\x1e")

def many(value, depth):
    # An iterator may have no end, so the items behind the first 50 are not compared.
    parts = []
    for item in value:
        if len(parts) == 50:
            parts.append("more")
            break
        parts.append(show(item, depth + 1))
    return parts

def show(value, depth=0):
    kind = name_of(value)
    if depth > 4:  # a list may contain itself
        return "deep"
    if kind in PLAIN:
        return repr(value)
    if kind in ("list", "tuple", "ListSub", "TupleSub"):
        return kind + "[" + ", ".join([show(item, depth + 1) for item in value]) + "]"
    if kind in ("set", "frozenset"):  # sorted, because Python promises no order here
        return kind + "{" + ", ".join(sorted([show(item, depth + 1) for item in value])) + "}"
    if kind in ("dict", "DictSub"):
        return kind + "{" + ", ".join([show(key, depth + 1) + ": " + show(value[key], depth + 1) for key in value]) + "}"
    if kind == "Sink":
        return show(value.parts, depth)
    if kind == "Plain":
        return "Plain with " + show(value.attr, depth)
    if kind in MINE:
        try:
            return kind + " with " + show(value.__dict__["last"], depth)
        except BaseException:
            return kind
    if isinstance(value, type):
        return "class " + value.__name__
    if isinstance(value, BaseException):
        return "error " + kind + show(value.args, depth + 1)
    if kind in ("StrSub", "IntSub"):
        return kind + " " + str(value)
    if kind == "memoryview":
        return "memoryview " + repr(value.tobytes())
    if callable(value):  # its type is an internal of the engine; the forms repr(x) and type(x).__name__ compare it
        return "something to call"
    if kind in ("dict_keys", "dict_values", "dict_items") or hasattr(value, "__next__"):
        return "[" + ", ".join(many(value, depth)) + "]"
    return "some object"

def item(function, makers):
    try:
        values = [maker() for maker in makers]
    except BaseException as error:
        return "V" + name_of(error) + "\x1d" + str(error)
    try:
        result = function(*values)
    except BaseException as error:
        try:
            return "E" + name_of(error) + "\x1d" + str(error)
        except BaseException as other:
            return "E" + name_of(error) + "\x1d"
    try:
        text = show(result)
        kind = name_of(result)
        if text == "something to call":  # see show()
            kind = "callable"
        return "R" + kind + "\x1d" + text
    except BaseException as error:
        return "S" + name_of(error) + "\x1d" + str(error)

def program(source):
    space = {"__name__": "__main__"}
    exec(SETUP, space)
    log = space["seen"]
    end = ""
    try:
        exec(source, space)
    except SyntaxError as error:
        return "CSyntaxError\x1d" + str(error)
    except BaseException as error:
        end = ", then " + name_of(error)
    try:
        return "Rprogram\x1d" + ", ".join([show(values)[5:-1] for values in log]) + end
    except BaseException as error:
        return "S" + name_of(error) + "\x1d" + str(error)

def programs(number, sources, loud):
    results = []
    for column, source in sources:
        result = one_line(program(source))
        if loud:
            print("\n\x1eS|" + str(column) + "|" + result, flush=True)
        results.append(result)
    if not loud:
        print("\n\x1eR|" + str(number) + "|" + "\x1f".join(results), flush=True)

def clean():
    """An engine may allow `int.attr = 5`. That may not change what a later combination sees."""
    for owner in (int, Plain):
        try:
            del owner.attr
        except BaseException:
            pass

def row(number, code, first, axes, skip, start, stop, loud):
    function, why = None, ""
    try:
        function = make(code)
    except BaseException as error:
        why = "C" + name_of(error) + "\x1d" + str(error)
    results = []
    for column in range(start, stop):
        if column in skip:
            result = "X"
        elif function is None:
            result = why
        else:
            picked, rest = [], column
            for axis in reversed(axes):
                picked.append(axis[rest % len(axis)])
                rest = rest // len(axis)
            picked.reverse()
            result = item(function, first + picked)
            if ".attr" in code:
                clean()
        result = one_line(result)
        if loud:
            print("\n\x1eS|" + str(column) + "|" + result, flush=True)
        results.append(result)
    if not loud:
        print("\n\x1eR|" + str(number) + "|" + "\x1f".join(results), flush=True)
'''


class Table(NamedTuple):
    template: str  # such as "x + y"
    axes: tuple[tuple[str, ...], ...]  # labels of the values, one axis per letter
    group: str  # operators, functions, methods, protocols or syntax
    letters: str = "xyzw"

    def labels(self, row: int, column: int) -> list[str]:
        indexes = [] if len(self.axes) < 2 else [row]
        rest: list[int] = []
        for axis in reversed(self.axes[len(indexes) :]):
            column, index = divmod(column, len(axis))
            rest.insert(0, index)
        return [axis[index] for axis, index in zip(self.axes, indexes + rest)]

    @property
    def rows(self) -> int:
        return 1 if len(self.axes) < 2 else len(self.axes[0])

    @property
    def columns(self) -> int:
        size = 1
        for axis in self.axes[0 if len(self.axes) < 2 else 1 :]:
            size *= len(axis)
        return size


def function_source(table: Table) -> str:
    lines = table.template.replace("; out", "\nout").split("\n")
    lines[-1] = f"return ({lines[-1]})"
    if "out" in table.template:
        lines.insert(0, "out = Sink()")
    letters = ", ".join(table.letters[: len(table.axes)])
    return f"def made({letters}):\n" + "\n".join(f"    {line}" for line in lines) + "\n"


def _one_method() -> tuple[str, dict[str, str]]:
    """The classes with one special method, and an expression for each label."""
    source, makers = [], {}
    bodies = {f"{head}: {' '.join(body.split())}": f"    def {head}:\n        {body}\n" for head, variants in data.ONE_METHOD.items() for body in variants}
    bodies |= {name: f"{body}\n" for name, body in data.BOTH_CONTEXT.items()}
    for index, (label, body) in enumerate(bodies.items()):
        source.append(f"class Only{index}:\n{body}")
        makers[f"<{label}>"] = f"Only{index}()"
    return "\n".join(source), makers


ONE_SOURCE, ONE_MAKERS = _one_method()
INDEX_OBJECT = next(label for label in ONE_MAKERS if label.startswith("<__index__"))


def tables(surface: dict) -> list[Table]:
    values, small, tiny = tuple(data.VALUES), tuple(data.SMALL), tuple(data.TINY)
    one, partners = tuple(ONE_MAKERS), tuple(data.PARTNERS)
    indexes = tuple(INDEX_OBJECT if label.startswith("Only") else label for label in data.INDEXES)
    sequences, steps, assigned = tuple(data.SEQUENCES), tuple(data.STEPS), tuple(data.ASSIGNED)
    found = []
    pairs = [f"x {operator} y" for operator in data.BINARY + data.COMPARE]
    in_place = [f"old = x\nx {operator}= y\n[x, old]" for operator in data.BINARY]
    for template in pairs + in_place:
        found.append(Table(template, (values, values), "operators"))
        found.append(Table(template, (one, partners), "protocols"))
        found.append(Table(template, (partners, one), "protocols"))
    for template in data.UNARY + data.USES:
        found.append(Table(template, (values,), "operators" if template in data.UNARY else "uses"))
        found.append(Table(template, (one,), "protocols"))
    found += [
        Table("x[y]", (sequences, values + indexes[1:]), "operators"),
        Table("x[y:z]", (sequences, indexes, indexes), "operators"),
        Table("x[y:z:w]", (sequences, ("None", "0", "-2", "5"), ("None", "2", "-9"), steps), "operators"),
        Table("x[y] = z\nx", (sequences, indexes, assigned), "operators"),
        Table("x[y:z] = w\nx", (sequences, ("None", "1", "-1", "5"), ("None", "2", "0"), assigned), "operators"),
        Table("x[::y] = z\nx", (sequences, steps, assigned), "operators"),
        Table("del x[y]\nx", (sequences, values + indexes[1:]), "operators"),
        Table("del x[y:z]\nx", (sequences, indexes, indexes), "operators"),
        Table("del x[::y]\nx", (sequences, steps), "operators"),
    ]
    for name, entry in surface.items():
        if not name.startswith("builtins.") or "accepts" not in entry:
            continue
        path = name.removeprefix("builtins.")
        if entry["kind"] in ("function", "class") and path not in data.NEVER and entry.get("bases", [None])[-1:] != ["BaseException"]:
            found += _calls(path, entry, (), values, small, tiny, "functions")
    methods = [(name.removeprefix("builtins."), entry) for name, entry in surface.items() if name.startswith("builtins.") and entry["kind"] in ("method", "class-method")]
    for path, entry in methods:
        owner, _, method = path.partition(".")
        if owner in data.RECEIVERS:
            found += _calls(f"x.{method}", entry, tuple(data.RECEIVERS[owner]), values, small, tiny, "methods")
        if entry["kind"] == "class-method" and owner in data.CLASS_METHODS:
            found += _calls(path, entry, (), values, small, tiny, "methods")
    for name, entry in surface.items():
        owner, _, attribute = name.removeprefix("builtins.").partition(".")
        if name.startswith("builtins.") and entry["kind"] == "attribute" and owner in data.RECEIVERS and not attribute.startswith("_"):
            found.append(Table(f"x.{attribute}", (tuple(data.RECEIVERS[owner]),), "methods"))
    found.append(Table("CALL", (tuple(dict.fromkeys([*data.CALLS, *_exceptions(surface), *data.FORMS, *data.FIXED, *(code for codes in data.EXAMPLES.values() for code in codes)])),), "functions"))
    found += [Table(name, axes, "syntax") for name, axes in syntax.axes()]
    merged: dict[tuple, Table] = {}
    for table in found:  # str.count and bytes.count share a template, and the receivers tell them apart
        merged.setdefault((table.template, table.axes), table)
    return list(merged.values())


def _exceptions(surface: dict) -> list[str]:
    """Make each built-in exception with no argument and with one to three."""
    found = []
    for name, entry in surface.items():
        path = name.removeprefix("builtins.")
        if path == "BaseException" or path != name and entry["kind"] == "class" and entry.get("bases", [None])[-1:] == ["BaseException"]:
            for given in ("", "'a'", "'a', 2", "'a', 2, None"):
                if given.count(",") + bool(given) in entry["accepts"]["counts"]:
                    found.append(f"e = {path}({given})\n[e.args, str(e), repr(e)]")
    return found


def _calls(path: str, entry: dict, receivers: tuple, values: tuple, small: tuple, tiny: tuple, group: str) -> list[Table]:
    """Call with no argument, with each value, with pairs, triples and with each keyword."""
    accepts = entry.get("accepts", {"counts": [0, 1, 2], "keywords": []})
    first = (receivers,) if receivers else ()
    letters = "yzw" if receivers else "xyz"
    show = "\n".join(["result = {}", "[result, x]"]) if receivers else "{}"
    found = []
    for count, axes in enumerate([(), (values,), (small, small), (tiny, tiny, tiny)]):
        if count <= 1 or count in accepts["counts"]:
            found.append(Table(show.format(f"{path}({', '.join(letters[:count])})"), first + axes, group))
    for keyword in accepts["keywords"]:
        for before in range(3):
            if before + 1 <= max(accepts["counts"], default=0) + 1:
                given = "".join(f"{letter}, " for letter in letters[:before])
                found.append(Table(show.format(f"{path}({given}{keyword}={letters[before]})"), first + (tiny,) * (before + 1), group))
    return found


def excluded(table: Table, labels: list[str]) -> bool:
    """Combinations without an end, or whose answer is a matter of taste."""
    template = table.template
    big = {data.BIG, data.HUGE}
    if ("**" in template and "{**" not in template and "func(" not in template or template.startswith("pow(")) and len(labels) > 1 and big & set(labels[1:]):
        return True  # 3 ** 2**62 never ends
    if " is " in template and "type" not in template and len(labels) == 2 and labels[0] == labels[1] and labels[0] not in ("None", "True", "False", "...", "NotImplemented", "int", "len", "func", "Plain"):
        return True  # an engine may keep one copy of equal values
    if " is not " in template and len(labels) == 2 and labels[0] == labels[1]:
        return True
    return ".pop()" in template and labels[:1] == ["{1, 2, 3}"]  # any item is right


class Row(NamedTuple):
    table: int
    index: int


def _program(all_tables: list[Table], rows: list[tuple[Row, int, int]], loud: bool) -> bytes:
    """A program for the given parts of rows: (row, first column, end)."""
    axes: dict[tuple[str, ...], int] = {}
    used: set[str] = set()
    lines = []
    for number, (row, start, stop) in enumerate(rows):
        table = all_tables[row.table]
        if table.group == "syntax":
            sources = [(column, syntax.source(table.template, table.labels(row.index, column))) for column in range(start, stop)]
            lines.append(f"programs({number}, {sources!r}, {loud})")
            continue
        rest = table.axes if len(table.axes) < 2 else table.axes[1:]
        first = [] if len(table.axes) < 2 else [table.axes[0][row.index]]
        used.update(first, *rest)
        skip = {column for column in range(start, stop) if excluded(table, table.labels(row.index, column))}
        first_text = ", ".join(f"M[{label!r}]" for label in first)
        axes_text = ", ".join(f"A{axes.setdefault(axis, len(axes))}" for axis in rest)
        if table.template == "CALL":  # each label is a program of its own
            for column in range(start, stop):
                code = function_source(Table(table.axes[0][column], (), table.group))
                lines.append(f"row('{number}.{column}', {code!r}, [], [], (), 0, 1, {loud})" if not loud else f"row({number}, {code!r}, [], [], (), 0, 1, True)")
            continue
        lines.append(f"row({number}, {function_source(table)!r}, [{first_text}], [{axes_text}], {skip or '()'}, {start}, {stop}, {loud})")
    full = "\n".join(f"    def __{name}__(self, other): return ['{name}', type(other).__name__]\n    def __r{name}__(self, other): return ['r{name}', type(other).__name__]" for name in data.SPECIAL.values())
    makers = "\n".join(f"M[{label!r}] = maker({_maker(label)!r})" for label in sorted(used))
    source = [
        data.CLASSES.replace("@@FULL@@", full),
        ONE_SOURCE,
        'PLAIN = ("NoneType", "bool", "int", "float", "complex", "str", "bytes", "bytearray", "range", "slice", "ellipsis", "NotImplementedType")',
        f"MINE = {('Full', *(f'Only{index}' for index in range(len(ONE_MAKERS))))!r}",
        PRELUDE,
        f"SETUP = {syntax_values.SETUP!r}",
        "def broken(error):\n    def fail(): raise error\n    return fail",
        "def maker(code):\n    try:\n        return make(code)\n    except BaseException as error:\n        return broken(error)",
        'print("\\n\\x1eBEGIN", flush=True)',
        "M = {}",
        makers,
        *(f"A{index} = [{', '.join(f'M[{label!r}]' for label in axis)}]" for axis, index in axes.items()),
        *lines,
        'print("\\n\\x1eEND")',
    ]
    return "\n".join(source).encode()


def _maker(label: str) -> str:
    name = label.partition("(")[0]
    before = f"    class {name}({data.SUBCLASSES[name]}): pass\n" if name in data.SUBCLASSES else ""
    return f"def made():\n{before}    return {ONE_MAKERS.get(label, label)}\n"


def _lines(host: Program, source: bytes, timeout: float) -> tuple[str, list[str]]:
    observed, _ = run(Case(Path("matrix"), "matrix", source, timeout=timeout), host, prefix="kfc-matrix-")
    text = observed.stdout.encode("latin-1").decode("utf-8", "surrogateescape")
    if "\x1eBEGIN" not in text:
        raise SystemExit(f"the matrix program did not start: {observed.status} {observed.stderr[-600:]}")
    return observed.status, [line[1:] for line in text.split("\n") if line.startswith("\x1e")]


def _limited(program: Program) -> Program:
    """A result that needs too much memory must fail quickly and may not trouble the machine."""
    return Program(["/bin/sh", "-c", f'ulimit -v {MEMORY_KB} 2>/dev/null; exec "$@"', "sh", *program.command])


def _run_rows(host: Program, all_tables: list[Table], rows: list[Row]) -> dict[Row, list[str]]:
    results: dict[Row, list[str]] = {}
    waiting = list(rows)
    while waiting:
        parts = [(row, 0, all_tables[row.table].columns) for row in waiting]
        status, lines = _lines(host, _program(all_tables, parts, loud=False), TIMEOUT)
        calls: dict[int, dict[int, str]] = {}
        for line in lines:
            kind, _, rest = line.partition("|")
            if kind == "R":
                number, _, answers = rest.partition("|")
                if "." in number:
                    calls.setdefault(int(number.split(".")[0]), {})[int(number.split(".")[1])] = answers
                else:
                    results[waiting[int(number)]] = answers.split("\x1f")
        for number, answers in calls.items():
            if len(answers) == all_tables[waiting[number].table].columns:
                results[waiting[number]] = [answers[column] for column in sorted(answers)]
        left = [row for row in waiting if row not in results]
        if left:
            results[left[0]] = _one_by_one(host, all_tables, left[0], status)
            left = left[1:]
        waiting = left
    return results


def _one_by_one(host: Program, all_tables: list[Table], row: Row, status: str) -> list[str]:
    """The process ended in this row. Find the combination and go on behind it."""
    table = all_tables[row.table]
    answers: list[str] = []
    while len(answers) < table.columns:
        begin = len(answers)
        stop = begin + 1 if table.template == "CALL" else table.columns
        status, lines = _lines(host, _program(all_tables, [(row, begin, stop)], loud=True), HANG_AFTER)
        answers += [line.split("|", 2)[2] for line in lines if line.startswith("S|")]
        if len(answers) < stop:
            answers.append(f"K{'it hangs' if status == 'timeout' else 'the process ends with ' + status.replace(':', ' ')}\x1d")
    return answers


def answers(host: Program, all_tables: list[Table], jobs: int) -> dict[Row, list[str]]:
    rows = [Row(number, index) for number, table in enumerate(all_tables) for index in range(table.rows)]
    batches, size = [[]], 0
    for row in rows:
        table = all_tables[row.table]
        columns = table.columns * (PROGRAM_WEIGHT if table.group == "syntax" else 1)
        if size + columns > ROWS_AT_ONCE and batches[-1]:
            batches.append([])
            size = 0
        batches[-1].append(row)
        size += columns
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        found = pool.map(lambda batch: _run_rows(_limited(host), all_tables, batch), batches)
    return {row: value for part in found for row, value in part.items()}
