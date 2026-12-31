"""The forms in which a callable can be called, and which of them something checks.

A form is a number of positional arguments, such as `2`, or one keyword, such as `key=`. `**` stands for keywords of any name. The inventory
asks CPython which forms a callable takes, and whether Kipferl takes them too. It passes a meaningless object, so it says nothing about the
result. For that a form needs a real call: the matrix has one for every form of the built-in functions and methods, and a case may have one.
"""

import ast
from collections.abc import Callable, Iterable, Iterator
from typing import NamedTuple

from . import inventory, matrix
from . import matrix_values as data
from .surface_config import REFUSED

ENDLESS = 3  # a function that takes any number of arguments is called with up to three of them
CALLABLE = ("function", "class", "method", "class-method")
ANY = "**"


def order(form: str) -> tuple:
    return (not form.isdigit(), form == ANY, form)


def accepted(entry: dict) -> list[str]:
    """Every form that CPython takes. Empty if nobody knows, because the callable has no signature and must not be probed."""
    if entry["kind"] not in CALLABLE:
        return []
    parameters = [(name, kind) for name, kind in entry.get("parameters", []) if name != "self"]
    variadic = any(kind == "VAR_POSITIONAL" for _, kind in parameters)
    if accepts := entry.get("accepts"):
        counts, keywords, extra = accepts["counts"], accepts["keywords"], accepts["any_keyword"]
        if variadic or entry["signature"] is None and "unclear" not in accepts and len(counts) > ENDLESS and counts[-1] == 5:  # 5 is where the probe stops
            counts = [count for count in counts if count <= ENDLESS]
    elif entry.get("signature") is not None:
        required = entry.get("required", [])
        places = [name for name, kind in parameters if kind.startswith("POSITIONAL")]
        least = sum(name in required for name in places)
        only_named = any(name in required for name, kind in parameters if kind == "KEYWORD_ONLY")
        counts = [] if only_named else list(range(least, max(len(places), ENDLESS if variadic else 0) + 1))
        keywords, extra = [name for name, kind in parameters if kind in ("POSITIONAL_OR_KEYWORD", "KEYWORD_ONLY")], any(kind == "VAR_KEYWORD" for _, kind in parameters)
    else:
        return []
    return [*map(str, counts), *(f"{name}=" for name in sorted(keywords)), *([ANY] if extra else [])]


def in_core(name: str) -> bool:
    """Is this name the task of the matrix? An open file also belongs to builtins, but cases are better for it."""
    path = name.removeprefix("builtins.")
    return path != name and ("." not in path or path.partition(".")[0] not in ("TextFile", "BinaryFile"))


def used(count: int | None, keywords: Iterable[str]) -> set[str]:
    """The forms that one call has. The number of arguments counts only when nothing is passed by name."""
    named = {f"{name}=" for name in keywords}
    return named or ({str(count)} if count is not None else set())


def known(entry: dict, found: Iterable[str]) -> list[str]:
    """What a call showed, in the terms of `accepted`: a keyword that only `**` takes is one form for all of them."""
    wanted = accepted(entry)
    plain = {ANY if form.endswith("=") and form not in wanted and ANY in wanted else form for form in found}
    return sorted(plain & set(wanted), key=order)


def _type(node: ast.expr, made_by: dict[str, str]) -> str:
    """The built-in type of an expression, if that is plain to see."""
    if isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
        return made_by.get(node.func.id, node.func.id)
    try:
        return type(ast.literal_eval(node)).__name__
    except ValueError:
        return ""


def _calls(tree: ast.AST, owners: dict[str, str], surface: dict) -> Iterator[tuple[str, set[str]]]:
    """The calls of built-in names in a piece of code: `zip`, or `str.split` when the type of the object is plain to see."""
    nodes = list(ast.walk(tree))
    made_by = {"gen": "generator"} | {node.name: "generator" for node in nodes if isinstance(node, ast.FunctionDef) and any(isinstance(item, ast.Yield) for item in ast.walk(node)) and node.name != "made"}
    known_types = owners | {node.targets[0].id: _type(node.value, made_by) for node in nodes if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name)}
    for node in nodes:
        if not isinstance(node, ast.Call) or any(item.arg is None for item in node.keywords):
            continue
        count = None if any(isinstance(item, ast.Starred) for item in node.args) else len(node.args)
        if isinstance(node.func, ast.Name):
            name = node.func.id
        elif isinstance(node.func, ast.Attribute):
            value = node.func.value
            by_class = isinstance(value, ast.Name) and value.id not in known_types
            owner = value.id if by_class else known_types[value.id] if isinstance(value, ast.Name) else _type(value, made_by)
            name = f"{owner}.{node.func.attr}"
            if by_class and count and surface.get(f"builtins.{name}", {}).get("kind") == "method":
                count -= 1  # `str.upper('a')` passes the object too
        else:
            continue
        yield name, used(count, [item.arg for item in node.keywords if item.arg])


def called(tree: ast.AST, owners: dict[str, str]) -> set[str]:
    """The built-in names that a piece of code calls."""
    return {name for name, _ in _calls(tree, owners, {})}


def in_matrix(surface: dict, tables: list[matrix.Table], answers: dict[matrix.Row, list[str]]) -> dict[str, set[str]]:
    """The forms of built-in names that the matrix calls and that give a result in CPython."""
    receivers = {tuple(labels): owner for owner, labels in data.RECEIVERS.items()}
    found: dict[str, set[str]] = {}
    for number, table in enumerate(tables):
        if table.group == "syntax":
            continue
        if table.template == "CALL":
            row = answers[matrix.Row(number, 0)]
            pieces = [(label, {}, [answer]) for label, answer in zip(table.axes[0], row)]
        else:
            owner = receivers.get(table.axes[0]) if table.axes else None
            pieces = [(table.template, {"x": owner} if owner else {}, [answer for index in range(table.rows) for answer in answers[matrix.Row(number, index)]])]
        for code, owners, results in pieces:
            try:
                tree = ast.parse(matrix.function_source(matrix.Table(code, (), table.group)))
            except SyntaxError:
                continue
            for name, form in _calls(tree, owners, surface):
                if any(result.startswith(("R", data.ENDS_WITH.get(name, "R"))) for result in results):
                    found.setdefault(name, set()).update(form)
    return found


class _Without(ast.NodeTransformer):
    """Take one keyword away from every call."""

    def __init__(self, keyword: str):
        self.keyword = keyword

    def visit_Call(self, node: ast.Call) -> ast.Call:
        self.generic_visit(node)
        node.keywords = [item for item in node.keywords if item.arg != self.keyword]
        return node


def _keywords(tree: ast.AST) -> set[str]:
    return {item.arg for node in ast.walk(tree) if isinstance(node, ast.Call) for item in node.keywords if item.arg}


def _shows(answer: str, without: str) -> bool:
    """Did the argument change the answer? A TypeError only says that its type was looked at."""
    word = lambda text: text if text.startswith("R") else text.partition("\x1d")[0]
    return word(answer) != word(without) and not answer.startswith("ETypeError")


def ignored(surface: dict, tables: list[matrix.Table], answers: dict[matrix.Row, list[str]], ask: Callable[[list[matrix.Table]], dict[matrix.Row, list[str]]]) -> list[str]:
    """Keywords of built-in names that no call of the matrix needs: every answer of CPython is the same without them.

    Kipferl could take such a keyword and ignore it, and nothing would tell.
    """
    receivers = {tuple(labels): owner for owner, labels in data.RECEIVERS.items()}
    fewer, calls = [], []
    for number, table in enumerate(tables):
        if table.group == "syntax":
            continue
        own = table.template == "CALL"
        for column, code in enumerate(table.axes[0] if own else [table.template]):
            try:
                tree = ast.parse(code)
            except SyntaxError:
                continue
            owners = {"x": receivers[table.axes[0]]} if not own and table.axes and table.axes[0] in receivers else {}
            for keyword in _keywords(tree):
                names = {name for name, form in _calls(ast.parse(matrix.function_source(matrix.Table(code, (), table.group))), owners, surface) if f"{keyword}=" in form}
                text = ast.unparse(_Without(keyword).visit(ast.parse(code)))
                fewer.append(matrix.Table("CALL", ((text,),), table.group) if own else table._replace(template=text))
                before = [[answers[matrix.Row(number, 0)][column]]] if own else [answers[matrix.Row(number, row)] for row in range(table.rows)]
                calls.append((names, keyword, before))
    after = ask(fewer)
    shown = set()
    for index, (names, keyword, before) in enumerate(calls):
        if any(_shows(*pair) for row, answer in enumerate(before) for pair in zip(answer, after[matrix.Row(index, row)])):
            shown |= {(name, f"{keyword}=") for name in names}
    found = []
    for name, entry in surface.items():
        path = name.removeprefix("builtins.")
        if in_core(name) and path not in data.NOT_CALLED:
            named = [form for form in accepted(entry) if form.endswith("=") and (path, form) not in shown and form not in data.NO_EFFECT.get(path, "").split()]
            if named:
                found.append(f"{path}: the answers are the same without {', '.join(named)}")
    return found


def gaps(surface: dict, tables: list[matrix.Table], answers: dict[matrix.Row, list[str]]) -> list[str]:
    """Every form of a built-in function, class or method without a call in the matrix. There may be none."""
    found, problems = in_matrix(surface, tables, answers), []
    for name, entry in surface.items():
        path = name.removeprefix("builtins.")
        if not in_core(name) or entry["kind"] not in CALLABLE or path in data.NOT_CALLED:
            continue
        forms = accepted(entry)
        if not forms and path not in found:
            problems.append(f"{path}: nobody knows its forms. Add a sample or its keywords to surface_config.py")
        # A subclass without a method of its own shares the one of its base.
        shared = found.get(path, set()).union(*(found.get(f"{base}.{path.partition('.')[2]}", set()) for base in surface.get(name.rpartition(".")[0], {}).get("bases", []) if "." in path))
        missing = [form for form in forms if form not in known(entry, shared)]
        if missing:
            problems.append(f"{path}: no call with {', '.join(missing)}")
    return problems


def refused(entry: dict) -> list[str]:
    return [*map(str, entry.get("rejected_counts", [])), *(f"{name}=" for name in entry.get("rejected_keywords", []))]


def unexplained(found: dict[str, list[str]]) -> list[str]:
    """Refused forms without a reason, and reasons without a refused form. `found` has every name that exists, also those that refuse nothing."""
    problems = []
    for name, forms in sorted(found.items()):
        accepted_so, _ = REFUSED.get(name, ("", ""))
        new, old = [form for form in forms if form not in accepted_so.split()], [form for form in accepted_so.split() if form not in forms]
        if new:
            problems.append(f"{name.removeprefix('builtins.')} refuses {said(new)}")
        if old:
            problems.append(f"{name.removeprefix('builtins.')} accepts {said(old)} now, so REFUSED in harness/surface_config.py is out of date")
    return problems


def looser(symbols: dict) -> list[str]:
    """Names that also accept a call that CPython refuses."""
    return sorted(name for name, entry in symbols.items() if any(reason.startswith(inventory.ALSO_ACCEPTS) or reason == inventory.ANY_KEYWORD for reason in entry.get("reasons", [])))


class Row(NamedTuple):
    name: str
    tested: list[str]
    unchecked: list[str]  # a case passes the keyword, but its output is the same without it
    refused: list[str]
    untested: list[str]


def rows(symbols: dict, surface: dict) -> Iterator[Row]:
    """Each callable of a module that Kipferl has. The built-in names are the task of the matrix."""
    for name, entry in sorted(symbols.items()):
        described = surface.get(name)
        if described is None or in_core(name) or entry["status"] == "missing":
            continue
        tested, unchecked, no = entry.get("forms", []), entry.get("forms_unchecked", []), refused(entry)
        yield Row(name, tested, unchecked, [form for form in no if form not in tested], [form for form in accepted(described) if form not in (*tested, *unchecked, *no)])


WORDS = ("tested", "unchecked", "refused", "untested")


def total(symbols: dict, surface: dict) -> dict[str, int]:
    found = list(rows(symbols, surface))
    return {word: sum(len(getattr(row, word)) for row in found) for word in WORDS}


def by_module(symbols: dict, surface: dict) -> dict[str, list[Row]]:
    modules = [name for name, entry in surface.items() if entry["kind"] == "module"]
    found: dict[str, list[Row]] = {}
    for row in rows(symbols, surface):
        found.setdefault(max((module for module in modules if row.name.startswith(module + ".")), key=len, default=""), []).append(row)
    return found


def said(forms: list[str]) -> str:
    """Words for a reader: `[0, 1, key=]` is "0 or 1 arguments, `key=`"."""
    counts = [form for form in forms if form.isdigit()]
    parts = [" or ".join(counts) + (" argument" if counts == ["1"] else " arguments")] if counts else []
    return ", ".join(parts + ["keywords of any name" if form == ANY else f"`{form}`" for form in forms if not form.isdigit()])


def render(symbols: dict, surface: dict) -> list[str]:
    """The part of STATUS.md about the forms of a call."""
    modules, sums = by_module(symbols, surface), total(symbols, surface)
    core = {name: entry for name, entry in sorted(symbols.items()) if in_core(name) and entry["status"] != "missing" and refused(entry)}
    line = lambda name, found: f"- `{name.removeprefix('builtins.')}`: {said(found)}" + (f". Reason: {REFUSED[name][1]}" if name in REFUSED else "")
    lines = [
        "## Forms of a call",
        "",
        "A form is a number of arguments, such as `dir()` and `dir(value)`, or a keyword, such as `sorted(values, key=...)`. The matrix calls every",
        "built-in function and method in every form that CPython takes. For the modules, a form counts as tested when a case that is written for",
        f"the name calls it that way and its output needs the keyword: {sums['tested']:,} forms are tested, {sums['untested']:,} are not. A case passes {sums['unchecked']:,} more",
        "keywords, but its output is the same without them. `python3 conformance/run.py forms json` lists all of them for a module. A tested form",
        "stays tested, so the list grows only when Kipferl gets a new name.",
        "",
        f"### Forms that Kipferl refuses ({sums['refused'] + sum(len(refused(entry)) for entry in core.values())})",
        "",
        *(line(name, refused(entry)) for name, entry in core.items()),
    ]
    for module in sorted(modules):
        lines += [line(row.name, row.refused) for row in modules[module] if row.refused]
    more = looser(symbols)
    lines += ["", f"The other way round, {len(more)} names also accept a call that CPython refuses. A script that works under CPython cannot notice that."]
    lines += ["", "### Forms without a test", "", "| Module | Tested | Passed without effect | Not tested |", "| --- | --- | --- | --- |"]
    lines += [f"| `{module}` | " + " | ".join(str(sum(len(getattr(row, word)) for row in found)) for word in ("tested", "unchecked", "untested")) + " |" for module, found in sorted(modules.items()) if any(row.tested or row.unchecked or row.untested for row in found)]
    return lines


def lost(old: dict, old_surface: dict, new: dict, surface: dict) -> list[tuple[str, str]]:
    """What is worse than in an older status: (name, problem). The list of untested forms may only grow by names that are new in Kipferl."""
    found = []
    for name, before in old["symbols"].items():
        now, entry = new["symbols"].get(name, {}), surface.get(name)
        if entry is None or name not in old_surface:
            continue
        forms, known_before = accepted(entry), accepted(old_surface[name])
        untested = [form for form in before.get("forms", []) if form in forms and form not in now.get("forms", [])]
        if untested:
            found.append((name, f"a case called it with {said(untested)}, and none does now"))
        forgotten = [form for form in known_before if form not in forms]
        if forgotten and old["python"] == new["python"]:
            found.append((name, f"the inventory forgot {said(forgotten)}"))
        if before["status"] in ("verified", "untested", "different"):
            worse = [form for form in refused(now) if form in known_before and form not in refused(before) and form not in before.get("not_compared", [])]
            if worse:
                found.append((name, f"it refuses {said(worse)} now"))
    return found
