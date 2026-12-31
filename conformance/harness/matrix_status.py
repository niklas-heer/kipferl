"""The section `matrix` of status.json: what was tried, what differs, and what got worse since an earlier commit.

A list of labels stands for every combination of them, so [["()", "(1,)"], ["3"]] for `x * y` means () * 3 and (1,) * 3. "*" stands for
every value of that axis. README.md documents the format.
"""

import ast
import collections
import hashlib
import itertools
import json
import re
from collections.abc import Callable, Iterator
from pathlib import Path

from . import forms, inventory, matrix, matrix_causes, matrix_compare, matrix_values, syntax, syntax_values
from .compare import RESULT
from .execute import Program, python_program

SURFACE = inventory.SURFACE / "cpython-3.12-linux.json"
HERE = Path(__file__).parent
# Everything that decides which combinations exist and how a result is written down.
GENERATOR = ("matrix.py", "matrix_values.py", "syntax.py", "syntax_values.py")
CRASH = "crash"
EXAMPLE_ORDER = ("dies", "raises", "compile", "value", "accepts", "novalue", "type", "later", "other error")


def generator_digest() -> str:
    digest = hashlib.sha256(SURFACE.read_bytes())
    for name in GENERATOR:
        digest.update((HERE / name).read_bytes())
    return digest.hexdigest()


def cover(items: set[tuple[int, ...]], axes: tuple[tuple[str, ...], ...]) -> list[list]:
    """Write combinations as products of lists. Rows with the same rest share one entry."""
    if not axes:
        return [[]]
    rests: dict[int, set] = collections.defaultdict(set)
    for item in items:
        rests[item[0]].add(item[1:])
    same: dict[frozenset, list[int]] = {}
    for index in sorted(rests):
        same.setdefault(frozenset(rests[index]), []).append(index)
    found = []
    for rest, indexes in same.items():
        labels = "*" if len(indexes) == len(axes[0]) else [axes[0][index] for index in indexes]
        found += [[labels, *tail] for tail in cover(set(rest), axes[1:])]
    return found


def written(form: str, labels: tuple[str, ...] | list[str]) -> str:
    """The construct with its values put in, as a person would write it."""
    if form == "CALL":
        return labels[0]
    if ": " in form.split("(")[0] and form.partition(": ")[0] in ("place", "block", "pattern"):
        return f"{labels[-1]} as {form}"
    if form == "program":
        return f"the program '{labels[0]}'"
    form = re.sub(r"^result = (.*); \[result, x\]$", r"\1", re.sub(r"^old = x; (.*); \[x, old\]$", r"\1", form))
    values = dict(zip("xyzw", labels))
    simple = lambda label: label if re.fullmatch(r"[\w.]+|[\[({'\"b].*|\w+\(.*\)", label) else f"({label})"
    return re.sub(r"(?<![\w'.])([xyzw])(?![\w'])", lambda match: simple(values[match[1]]) if match[1] in values else match[1], form)


def _source(form: str, labels: tuple[str, ...]) -> str:
    """The code of a combination, for STATUS.md."""
    if "; " in form and form.partition(": ")[0] not in ("place", "block", "pattern", "program", "CALL"):
        # The last part shows the result and the changed values together, so the code has to do the same.
        steps = form.split("; ")
        return "\n".join([f"{letter} = {label}" for letter, label in zip("xyzw", labels)] + steps)
    if form == "program" or form.partition(": ")[0] in ("place", "block", "pattern"):
        return syntax.source(form, ("module", *labels[1:]) if form.startswith("place: ") else labels)
    return written(form, labels)


def _example(key: str, items: list[matrix_compare.Found], everything: dict[str, matrix_compare.Found]) -> dict:
    """The example that people chose. Without one, or when it matches by now: a whole wrong answer before another exception, short before long.

    A cause that gives another result anywhere shows such an example, because an error is the smaller problem.
    """
    silent = [item for item in items if matrix_causes.effect_of(item.difference) == RESULT]

    def rank(item: matrix_compare.Found) -> tuple:
        difference = item.difference
        text = _source(difference.template, difference.labels)
        return (any("Full()" in label or label.startswith("<__") for label in difference.labels), EXAMPLE_ORDER.index(difference.kind), len(text), text)

    chosen = [everything[code] for code in matrix_values.EXAMPLES.get(key, ()) if code in everything]
    chosen = [item for item in chosen if not silent or matrix_causes.effect_of(item.difference) == RESULT] or [min(silent or items, key=rank)]
    difference = chosen[0].difference
    return {"effect": matrix_causes.effect_of(difference), "code": _source(difference.template, difference.labels), "cpython": difference.python[:160], "kipferl": difference.kipferl[:160]}


def section(tables: list[matrix.Table], python: dict, kipferl: dict, core: dict | None = None) -> dict:
    found = matrix_compare.compare(tables, python, kipferl)
    cannot_make: dict[str, str] = {}
    for item in found:
        if item.difference.kind == "novalue":
            for label in item.difference.labels:
                if label not in cannot_make and _alone_fails(tables, kipferl, label):
                    cannot_make[label] = item.cause
    axes: dict[tuple[str, ...], str] = {}
    constructs: dict[str, dict] = {}
    by_table: dict[int, dict[str, set]] = collections.defaultdict(lambda: collections.defaultdict(set))
    counts: collections.Counter = collections.Counter()
    for item in found:
        table = tables[item.row.table]
        counts[item.row.table] += 1
        if item.difference.kind != "novalue":
            place = tuple(axis.index(label) for axis, label in zip(table.axes, item.difference.labels))
            by_table[item.row.table][item.cause].add(place)
    for number, table in enumerate(tables):
        form = "; ".join(table.template.split("\n"))
        names = [axes.setdefault(axis, hashlib.sha256(json.dumps(axis).encode()).hexdigest()[:8]) for axis in table.axes]
        entry = constructs.setdefault(form, {"group": table.group, "tried": 0, "differ": 0, "tables": []})
        entry["tried"] += sum(answer[0] != "X" for index in range(table.rows) for answer in python[matrix.Row(number, index)])
        entry["differ"] += counts[number]
        part: dict = {"values": names}
        if number in by_table:
            part["differs"] = {cause: cover(places, table.axes) for cause, places in sorted(by_table[number].items())}
        entry["tables"].append(part)
    groups: dict[str, list] = collections.defaultdict(list)
    for item in found:
        groups[item.cause].append(item)
    calls = {item.difference.labels[0]: item for item in found if item.difference.template == "CALL"}
    causes = {}
    for key, items in groups.items():
        cause = matrix_causes.cause(key)
        about = {"about": cause.about, "likely": cause.likely, "cases": list(cause.cases), "hook": cause.hook} if cause else {"about": "not explained yet", "likely": matrix_causes.COMMON, "cases": [], "hook": ""}
        # One silent difference is enough: the sentence about it must not stand under "raises an error".
        causes[key] = {**about, "combinations": len(items), "example": _example(key, items, calls)}
    return {
        "generator_sha256": generator_digest(),
        "tried": sum(entry["tried"] for entry in constructs.values()),
        "differ": len(found),
        "error_texts": _error_texts(tables, python, kipferl),
        "core_differs_from_full": len(matrix_compare.compare(tables, kipferl, core)) if core is not None else None,
        "cannot_make": cannot_make,
        "causes": causes,
        "values": {name: list(axis) for axis, name in axes.items()},
        "constructs": constructs,
    }


def _error_texts(tables: list[matrix.Table], python: dict, kipferl: dict) -> dict:
    """How often the text of the right exception differs. The example is one that people chose, or the shortest of the most frequent wording."""
    count, groups = matrix_compare.other_texts(tables, python, kipferl)
    found: dict = {"compared": count, "differ": sum(map(len, groups.values()))}
    if groups:
        _, items = min(groups.items(), key=lambda group: (-len(group[1]), group[0]))
        code = lambda item: matrix_values.TEXT_EXAMPLES.get((item.template, item.labels)) or _source(item.template, item.labels)
        colon = lambda answer: answer.replace(" ", ": ", 1)[:160]
        everyday = {(item.template, item.labels): item for group in groups.values() for item in group}
        chosen = next((everyday[key] for key in matrix_values.TEXT_EXAMPLES if key in everyday), None)
        first = chosen or min(items, key=lambda item: (len(code(item)), code(item)))
        found["example"] = {"code": code(first), "cpython": colon(first.python), "kipferl": colon(first.kipferl)}
    return found


def _about_texts(texts: dict, code: Callable[[str], str]) -> str:
    """One sentence for STATUS.md."""
    if not texts["differ"]:
        return f"The text of the error is the same in all {texts['compared']:,} combinations that raise the right type of exception."
    example = texts["example"]
    return (
        f"The text of an error does not count as a difference above, but it differs in {texts['differ']:,} of the {texts['compared']:,} combinations that raise the right type of "
        f"exception: {code(example['code'])} gives {code(example['cpython'])} in CPython and {code(example['kipferl'])} in Kipferl."
    )


def _alone_fails(tables: list[matrix.Table], answers: dict, label: str) -> bool:
    """`bool(x)` needs only this one value, so its answer tells whether the value exists."""
    for number, table in enumerate(tables):
        if len(table.axes) == 1 and label in table.axes[0] and table.group != "syntax" and table.template != "CALL":
            return answers[matrix.Row(number, 0)][table.axes[0].index(label)][0] == "V"
    return False


def names(surface: dict, tables: list[matrix.Table], python: dict, found: list[matrix_compare.Found]) -> dict[str, dict]:
    """How often each built-in name and each kind of syntax gave the `same` result as in CPython, and how often it did `differ`.

    An error that both raise is no result. Of the syntax only the programs count, because each of them is about the syntax that it contains.
    """
    differs = {(item.row, item.column) for item in found}
    owners = {tuple(labels): owner for owner, labels in matrix_values.RECEIVERS.items()}
    counted: dict[str, dict] = {}
    for number, table in enumerate(tables):
        owner = owners.get(table.axes[0]) if table.axes else None
        shared = None if table.template in ("CALL", "program") else _names_in(table, table.template, owner)
        if shared is not None and not shared:
            continue
        for index in range(table.rows):
            for column, answer in enumerate(python[matrix.Row(number, index)]):
                differ = (matrix.Row(number, index), column) in differs
                if not differ and not answer.startswith("R"):
                    continue
                for name in _names_in(table, table.axes[0][column], None) if shared is None else shared:
                    if name in surface:
                        entry = counted.setdefault(name, {"same": 0, "differ": 0})
                        entry["differ" if differ else "same"] += 1
    return {name: entry for name, entry in sorted(counted.items())}


def _names_in(table: matrix.Table, code: str, owner: str | None) -> set[str]:
    """The names that the code of a table or of one of its labels is about."""
    if table.group == "syntax":
        return {f"syntax.{type(node).__name__}" for node in ast.walk(ast.parse(syntax_values.SNIPPETS[code]))} if table.template == "program" else set()
    try:
        tree = ast.parse(matrix.function_source(matrix.Table(code, (), table.group)))
    except SyntaxError:
        return set()
    read = {f"{owner}.{node.attr}" for node in ast.walk(tree) if owner and isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name) and node.value.id == "x"}
    return {f"builtins.{name}" for name in forms.called(tree, {"x": owner} if owner else {}) | read}


def measure(python: str, full: str, core: str | None, jobs: int) -> dict:
    if gaps := syntax.gaps():
        raise SystemExit("harness/syntax_values.py does not cover the grammar of this Python:\n" + "\n".join(gaps))
    surface = json.loads(SURFACE.read_text())
    tables = matrix.tables(surface)
    hosts = [python_program(python), *(Program([str(Path(binary).resolve()), "case.py"]) for binary in (full, core) if binary)]
    found = [matrix.answers(host, tables, jobs) for host in hosts]
    if missing := forms.gaps(surface, tables, found[0]):
        raise SystemExit("The matrix does not call these built-in names in every form. Add a call to FORMS in harness/matrix_values.py:\n" + "\n".join(missing))
    if ignored := forms.ignored(surface, tables, found[0], lambda fewer: matrix.answers(hosts[0], fewer, jobs)):
        raise SystemExit("The matrix would not notice that Kipferl ignores these keywords. Add a call to FORMS in harness/matrix_values.py that needs them:\n" + "\n".join(ignored))
    return section(tables, *found) | {"names": names(surface, tables, found[0], matrix_compare.compare(tables, *found[:2]))}


def _differing(status: dict) -> Iterator[tuple[str, tuple[str, ...], str]]:
    """Every combination that differs although its values exist: construct, labels and cause."""
    for form, entry in status["constructs"].items():
        for table in entry["tables"]:
            axes = [status["values"][name] for name in table["values"]]
            for cause, products in table.get("differs", {}).items():
                for product in products:
                    for labels in itertools.product(*(axis if part == "*" else part for part, axis in zip(product, axes))):
                        yield form, labels, cause


def worse(before: dict, after: dict) -> dict[str, list[str]]:
    """What matched before and differs now, per construct. Both must come from the same generator."""
    old = {(form, labels): cause for form, labels, cause in _differing(before)}
    found: dict[str, list[str]] = collections.defaultdict(list)
    for form, labels, cause in _differing(after):
        known = old.get((form, labels)) or next((before["cannot_make"][label] for label in labels if label in before["cannot_make"]), None)
        if known is None or cause == CRASH != known:
            what = "crashes or hangs now" if cause == CRASH else f"differs now ({cause})"
            found[form].append(f"{written(form, labels)} {what}")
    for label in after["cannot_make"]:
        if label not in before["cannot_make"]:
            found[f"value {label}"].append(f"the value {label} cannot be made any more")
    return found


def smaller(before: dict, after: dict) -> list[str]:
    """Constructs that nobody tries any more, or with fewer values."""
    return sorted(form for form, entry in before["constructs"].items() if after["constructs"].get(form, {"tried": 0})["tried"] < entry["tried"])


def _result(text: str, code: Callable[[str], str]) -> str:
    kind, colon, value = text.partition(": ")
    if not colon or " " in kind:  # an exception
        name, _, message = text.partition(" ")
        return f"{name}: {code(message[:90])}" if message else name
    if value in ("some object", "something to call"):
        return f"an object of the type {code(kind)}"
    return code(value.replace("list[", "[")[:90]) if value else "nothing"


def render(status: dict) -> list[str]:
    cell = lambda text: text.replace("|", "\\|").replace("`", "'")
    code = lambda text: "<br>".join(f"`` {cell(line)} ``" for line in text.split("\n"))
    lines = [
        "## The core of the language",
        "",
        "The matrix combines every operator, built-in function, method, special method and kind of syntax with values of all built-in types and",
        "compares each combination with CPython. These are the causes of everything that differs. The example is one of many combinations.",
    ]
    titles = {matrix_causes.COMMON: "An ordinary script can meet these", matrix_causes.SOMETIMES: "Some scripts meet these", matrix_causes.RARE: "Few scripts meet these"}
    order = [CRASH, matrix_causes.NEW, *(cause.key for cause in matrix_causes.CAUSES)]
    for likely in matrix_causes.LIKELY:
        keys = sorted((key for key, cause in status["causes"].items() if cause["likely"] == likely), key=order.index)
        if keys:
            lines += ["", f"### {titles[likely]}", "", "| What differs | Example | CPython | Kipferl | Case |", "| --- | --- | --- | --- | --- |"]
        for key in keys:
            cause = status["causes"][key]
            example = cause["example"]
            cases = ", ".join(f"[{name.rpartition('/')[2]}](cases/{name}.py)" for name in cause["cases"])
            lines.append(f"| {cell(cause['about'])} | {code(example['code'])} | {_result(example['cpython'], code)} | {_result(example['kipferl'], code)} | {cases} |")
    if not status["causes"]:
        lines += ["", "Nothing differs."]
    lines += [
        "",
        f"For background: {status['tried']:,} combinations, {status['differ']:,} differ. The number is no score, because one missing type counts in every combination",
        "that contains it. The order inside a table is a judgement of people, not a measurement.",
        "",
        _about_texts(status["error_texts"], code),
        "",
    ]
    return lines
